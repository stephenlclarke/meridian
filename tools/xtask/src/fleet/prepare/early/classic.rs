//! Early bare hulls preserve the original model units and separate physical references.
use super::*;
use std::collections::BTreeSet;

fn original(base: &Path, p: &Value) -> Result<Outputs> {
    let mut files = Outputs::new();
    for (name, h) in p["hashes"].as_object().ok_or("missing source pins")? {
        let bytes = fs::read(base.join(name))?;
        if *h != sha(&bytes) {
            return Err(format!("changed original {name}").into());
        }
        files.insert(name.clone(), bytes);
    }
    Ok(files)
}

fn verify(key: &str, p: &Value, files: &Outputs, r: &Value) -> Result<()> {
    let harrier = key == "sh026";
    let contract = model(&files["contract.toml"])?;
    let archive = parse(
        &files[if harrier {
            "pre-bare-native-export.json"
        } else {
            "native-export.json"
        }],
    )?;
    let id = key.to_ascii_uppercase();
    if [&contract, r, &archive].iter().any(|m| m["id"] != id)
        || contract["name"] != p["name"]
        || r["name"] != p["name"]
        || archive["sourcePath"] != p["archive"]
        || contract["source"]["geometryFile"] != p["archive"]
        || archive["sourceSHA256"] != p["digest"]
        || contract["source"]["geometrySHA256"] != p["digest"]
        || contract["geometry"]["nativeFaceLimit"] != 512
        || index(&p["levels"]["native"][1])? > 512
        || r["design"]["materials"] != r["nativeDesign"]["materials"]
    {
        return Err("wrong original metre source".into());
    }
    if harrier {
        if array(&archive["nativeDesign"]["faces"])?.len() != 2852
            || !string(&r["nativeDesign"]["source"])?.contains("fourpreviewmissilesremoved")
        {
            return Err("wrong Harrier historical or active input".into());
        }
    } else if archive["coordinateUnits"] != "metres" || archive["nativeDesign"] != r["nativeDesign"]
    {
        return Err("native design differs from approved archive".into());
    }
    for m in [&r["design"], &r["nativeDesign"]] {
        if m["license"] != "MIT"
            || m["appearanceLicense"] != "MIT"
            || m["paletteName"] != p["palette"]
            || (harrier
                && !string(&m["source"])?.contains("uniform30/4.192 authoringmetres/sourceunit"))
        {
            return Err("appearance or unit change".into());
        }
    }
    Ok(())
}

fn components(m: &Mesh, counts: &Value) -> Result<Vec<usize>> {
    let mut parent = (0..m.points.len()).collect::<Vec<_>>();
    let mut edges = BTreeSet::new();
    for &[a, b, c] in &m.triangles {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if !edges.insert((i, j)) {
                return Err("duplicate oriented edge".into());
            }
            let k = leader(&parent, i);
            parent[k] = leader(&parent, j);
        }
    }
    if edges.iter().any(|&(a, b)| !edges.contains(&(b, a))) {
        return Err("unpaired oriented edge".into());
    }
    let mut roots = BTreeMap::new();
    let ids = (0..parent.len())
        .map(|i| {
            let n = roots.len();
            *roots.entry(leader(&parent, i)).or_insert(n)
        })
        .collect();
    if counts != &json!([m.points.len(), m.triangles.len(), roots.len()]) {
        return Err("wrong connected component inventory".into());
    }
    Ok(ids)
}

fn harrier(detail: &Mesh, native: &Mesh, p: &Value) -> Result<Value> {
    let d = components(detail, &p["levels"]["detailed"])?;
    let n = components(native, &p["levels"]["native"])?;
    let mut labels = vec![Value::Null; 661];
    let mut mats = vec![BTreeSet::new(); 661];
    for (i, t) in detail.triangles.iter().enumerate() {
        mats[d[t[0]]].insert(index(&detail.source["faceMaterials"][i])?);
    }
    for (i, v) in array(&p["native"])?.iter().enumerate() {
        let old = index(v)?;
        let matching = n
            .iter()
            .enumerate()
            .filter(|&(k, &g)| {
                g == i
                    && d.iter()
                        .enumerate()
                        .any(|(j, &a)| a == old && native.points[k] == detail.points[j])
            })
            .count();
        if matching < 6 {
            return Err("Harrier native part mismatch".into());
        }
        labels[old] = p["labels"][i].clone();
    }
    for region in array(&p["panels"])? {
        let (a, b, s) = (index(&region[1])?, index(&region[2])?, index(&region[3])?);
        for j in a..b {
            if (j - a) % s == 0 {
                if mats[j]
                    .iter()
                    .any(|&m| !array(&region[4]).is_ok_and(|v| v.contains(&json!(m))))
                {
                    return Err("changed mount material".into());
                }
            } else if mats[j] != BTreeSet::from([4]) {
                return Err("changed vent panel material".into());
            }
            labels[j] = json!(format!("{}-{}", string(&region[0])?, (j - a) / s));
        }
    }
    for i in 645..661 {
        if mats[i] != BTreeSet::from([7]) {
            return Err("changed service panel".into());
        }
        labels[i] = json!(format!("centre-service-panel-{}", i - 645))
    }
    let mut plan = p.clone();
    plan["labels"] = Value::Array(labels);
    Ok(plan)
}

fn explorer(
    m: &Mesh,
    labels: &[&str],
    names: &[String],
    low: bool,
    counts: &Value,
) -> Result<Value> {
    let components = components(m, counts)?;
    let (vertices, faces) = parts::explorer(&m.points, &m.triangles, low);
    let mut groups = vec![None; vertices.len()];
    let (offsets, stride, rings, cuts) = if low {
        ([36, 92], 4, 5, [1, 2, 3])
    } else {
        ([388, 1124], 12, 28, [5, 14, 22])
    };
    for (face, original) in faces.iter().zip(&m.triangles) {
        let label = labels[components[original[0]]];
        let mut slot = names
            .iter()
            .position(|x| x == label || x == &format!("{label}-fore"))
            .ok_or("missing curve")?;
        if label.ends_with("-curved-support") {
            let start = offsets[usize::from(label.starts_with("right"))];
            let mut spans = original.map(|v| (v - start) / stride);
            spans.sort_unstable();
            if spans[2] >= rings
                || spans[2] - spans[0] > 1
                || (spans[2] == spans[0] && spans[0] != 0 && spans[0] != rings - 1)
            {
                return Err("unexpected arch span".into());
            }
            slot += cuts.partition_point(|&cut| cut <= spans[0]);
        }
        for (&i, &j) in face.iter().zip(original) {
            if groups[i].replace(slot).is_some_and(|g| g != slot) || vertices[i] != m.points[j] {
                return Err("arch split changed an original corner".into());
            }
        }
    }
    if vertices.len() != if low { 230 } else { 2938 } || groups.contains(&None) {
        return Err("wrong arch support counts".into());
    }
    Ok(json!({"vertices":vertices,"triangles":faces,"groups":groups}))
}

fn meshes(
    key: &str,
    p: &Value,
    detail: &Mesh,
    native: &Mesh,
) -> Result<(Vec<String>, Value, Value)> {
    if key == "sh032" {
        let labels = array(&p["labels"])?
            .iter()
            .map(string)
            .collect::<Result<Vec<_>>>()?;
        let low = array(&p["native"])?
            .iter()
            .map(|i| Ok(labels[index(i)?]))
            .collect::<Result<Vec<_>>>()?;
        let mut names = vec![];
        for &label in &labels {
            if label.ends_with("-curved-support") {
                names.extend(
                    ["fore", "fore-mid", "aft-mid", "aft"].map(|band| format!("{label}-{band}")),
                )
            } else if !names.iter().any(|s| s == label) {
                names.push(label.to_owned())
            }
        }
        let a = explorer(detail, &labels, &names, false, &p["levels"]["detailed"])?;
        let b = explorer(native, &low, &names, true, &p["levels"]["native"])?;
        return Ok((names, a, b));
    }
    let plan;
    let profile = if key == "sh026" {
        plan = harrier(detail, native, p)?;
        &plan
    } else {
        p
    };
    let (slots, a, b) = assign_levels(detail, native, profile)?;
    let mesh = |m: &Mesh, g: Vec<u8>| json!({"vertices":m.source["vertices"],"triangles":m.source["faces"],"groups":g});
    Ok((
        slots.into_iter().map(str::to_owned).collect(),
        mesh(detail, a),
        mesh(native, b),
    ))
}
pub(super) fn generate(key: &str, p: &Value, base: &Path, dir: &Path) -> Result<(Products, Value)> {
    let files = original(base, p)?;
    let r = model(&files["resource.toml"])?;
    verify(key, p, &files, &r)?;
    let detail = Mesh::new(&r["design"], 1.)?;
    let native = Mesh::new(&r["nativeDesign"], 1.)?;
    let (names, a, b) = meshes(key, p, &detail, &native)?;
    if names.len() != index(&p["groups"])? {
        return Err("changed support inventory".into());
    }
    let groups = array(&a["groups"])?
        .iter()
        .chain(array(&b["groups"])?)
        .map(|v| Ok(u8::try_from(index(v)?)?))
        .collect::<Result<Vec<_>>>()?;
    let mut out = streams(
        key,
        "source-piece-membership.bin",
        groups,
        document(&json!({"pieces":names,"roundingMetres":0.02}))?,
    )?;
    let id = key.to_ascii_uppercase();
    let textures = array(&detail.source["textures"])?
        .iter()
        .map(|t| &t["asset"])
        .collect::<Vec<_>>();
    let mut summary = json!({"id":id,"name":p["name"],"legacyRevision":p["revision"],"sourceUnits":"metres","metresPerSourceUnit":1});
    if key == "sh026" {
        summary["authoringMetresPerOriginalUnit"] = json!("1875/262")
    }
    summary["detail"] = level(&detail, &p["levels"]["detailed"])?;
    let mut low = level(&native, &p["levels"]["native"])?;
    low["faceLimit"] = json!(512);
    if key == "sh026" {
        low["activeInput"] = json!("resource.toml");
        summary["native"] = low;
        summary["historicalNative"] =
            json!({"faces":2852,"sourcePath":p["archive"],"sourceSha256":p["digest"]});
        summary["localVentPanelSupports"] = json!(139);
    } else {
        low["approvedSourcePath"] = p["archive"].clone();
        low["approvedSourceSha256"] = p["digest"].clone();
        summary["native"] = low;
    }
    if key == "sh032" {
        summary["supportIndexing"] = json!({"detailedVertices":2938,"nativeVertices":230,"sourceFaceCornerOrderPreserved":true})
    }
    summary["shapePieces"] = json!(names.len());
    summary["textures"] = json!(textures);
    summary["unmappedMaterialSlot"] = json!(u32::MAX);
    summary["pins"] = p["hashes"].clone();
    summary["outputs"] = pins(&out);
    let report = aperture::compute(key)?;
    let mut fixtures = read_json(&dir.join("FIXTURES.json"))?;
    for route in fixtures["routes"].as_array_mut().ok_or("missing routes")? {
        route["clearanceMillimetres"] =
            report["clearanceMillimetres"][string(&route["name"])?].clone();
    }
    let clear = sized_probes(&fixtures["routes"], |name| {
        if key == "sh029" && name.ends_with("-top-rail-gap") {
            0.02
        } else if key == "sh026" && name.ends_with("-empty-rail") {
            0.05
        } else {
            0.1
        }
    })?;
    let (materials, mut maps) = appearance(detail.source)?;
    if key == "sh026" {
        for m in &mut maps {
            if m["texture"].is_null() {
                m["uv"] = json!(([[0.0, 0.0]; 3]));
            }
        }
    }
    let mut provenance = json!({"sourceId":id,"revision":p["revision"],"sourceHashes":p["hashes"],"derivedHashes":summary["outputs"]});
    if let Some(refs) = p.get("physical") {
        for (file, h) in refs["sha256"].as_object().ok_or("missing references")? {
            if *h != sha(&fs::read(root().join("assets/fleet").join(key).join(file))?) {
                return Err("physical reference mismatch".into());
            }
        }
        provenance["originalPhysicalReferences"] = refs.clone();
    }
    provenance["license"] = json!(std::str::from_utf8(&files["LICENSE"])?);
    provenance["originalMetresPerUnit"] = json!(1);
    let mut studio = json!({"schema":1,"id":id,"name":p["name"],"metresPerUnit":1,"roundingMetres":0.02,"detail":a,"native":b,"materials":materials,"faceMaterials":detail.source["faceMaterials"],"nativeFaceMaterials":native.source["faceMaterials"],"faceTextures":maps,"engineering":null,"flight":{"maxSpeed":r["game"]["speed"]},"clearances":clear,"provenance":provenance});
    if !matches!(key, "sh026" | "sh027" | "sh029") {
        studio
            .as_object_mut()
            .ok_or("studio")?
            .shift_remove("nativeFaceMaterials");
    }
    out.push(("SOURCE-GEOMETRY.json".into(), document(&summary)?));
    out.push((string(&p["studio"])?.into(), encode_line(&studio)?));
    Ok((out, report))
}
