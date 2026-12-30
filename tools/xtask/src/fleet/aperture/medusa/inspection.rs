use super::*;
const RECEIPT: &str = "70e16aef81c70db0815c969143d60e9f57375251ed6e24515a44732524f87956";
const FANS: &str = "25f099509deb0b8e40bc2dafee0058920cb17f074283acf4324e884165da241c";
const SCALE: f64 = 5. / 41.;
const KEYS: [&str; 2] = ["design", "nativeDesign"];
struct Group {
    name: String,
    part: usize,
    points: Vec<usize>,
}
struct Source {
    ship: Value,
    owners: Value,
    receipt: Value,
    groups: Vec<Group>,
    faces: [Vec<usize>; 2],
}
fn intervals(part: &Value, native: bool) -> Result<Vec<Vec<usize>>> {
    let n = index(&part["vertexCount"])?;
    if part["index"] == 63 {
        let (rows, sides) = if native { (144, 16) } else { (256, 24) };
        require(n == rows * sides, "crown layout")?;
        return Ok((0..16)
            .map(|k| {
                (k * rows / 16..=(k + 1) * rows / 16)
                    .flat_map(|r| (0..sides).map(move |s| (r % rows) * sides + s))
                    .collect()
            })
            .collect());
    }
    let name = string(&part["name"])?;
    if [
        "central flowing surface fold",
        "propulsion organ connected stem",
        "propulsion organ breathing fold",
        "curved seed propulsion organ",
    ]
    .iter()
    .any(|p| name.starts_with(p))
    {
        let rows = if native { 20 } else { 36 };
        let sides = n / rows;
        require(n == sides * rows, "curved layout")?;
        return Ok((0..4)
            .map(|k| (k * (rows - 1) / 4 * sides..((k + 1) * (rows - 1) / 4 + 1) * sides).collect())
            .collect());
    }
    Ok(vec![(0..n).collect()])
}
fn ownership(m: &Value, parts: &Value, native: bool) -> Result<(Vec<Group>, Vec<usize>)> {
    let mesh = Mesh::new(m, 1.)?;
    let mut groups = vec![];
    let mut assignments = vec![];
    let mut at = 0;
    let mut dots = 0;
    let paint = array(&m["faceMaterials"])?;
    for (i, part) in array(parts)?.iter().enumerate() {
        let start = assignments.len();
        let end = start + index(&part["faceCount"])?;
        let n = index(&part["vertexCount"])?;
        let name = string(&part["name"])?;
        require(
            part["index"] == i
                && part["vertexStart"] == at
                && part["faceStart"] == start
                && end <= mesh.triangles.len()
                && paint.len() == mesh.triangles.len(),
            "component sequence",
        )?;
        let allowed: BTreeSet<usize> =
            serde_json::from_value(part["allowedSourceMaterials"].clone())?;
        require(
            paint[start..end]
                .iter()
                .map(index)
                .collect::<Result<BTreeSet<_>>>()?
                == allowed,
            "material assignment",
        )?;
        if name.starts_with("appended luminous projection dot") {
            dots += 1;
            require(allowed == BTreeSet::from([6]), "dot material")?;
        }
        let mut membership = vec![vec![]; n];
        let spans = intervals(part, native)?;
        for (s, indices) in spans.iter().enumerate() {
            for &j in indices {
                membership[j].push(groups.len());
            }
            let name = if spans.len() > 1 {
                format!("{name}/span-{:02}", s + 1)
            } else {
                name.into()
            };
            groups.push(Group {
                name,
                part: i,
                points: indices.iter().map(|&j| at + j).collect(),
            });
        }
        for &f in &mesh.triangles[start..end] {
            require(
                f.iter().all(|j| (at..at + n).contains(j)),
                "face crosses owner",
            )?;
            let [a, b, c] = f.map(|j| &membership[j - at]);
            assignments.push(
                *a.iter()
                    .find(|k| b.contains(k) && c.contains(k))
                    .ok_or("face crosses support")?,
            );
        }
        at += n;
    }
    require(
        dots == 510
            && groups.len() == 729
            && at == mesh.points.len()
            && assignments.len() == mesh.triangles.len(),
        "incomplete ownership",
    )?;
    Ok((groups, assignments))
}
fn load() -> Result<Source> {
    let receipt: Value = serde_json::from_slice(&stream::pin(
        &root().join(PROOF).join("FROZEN-SOURCES.json"),
        RECEIPT,
    )?)?;
    require(
        receipt["revision"] == "a11fe16924d87d06021816f9037952afcbac08db"
            && receipt["tree"] == "68fec574df12ddf74acb14747e0dd6839f478642",
        "archive identity",
    )?;
    let mut files = finite::inputs()?;
    let pins = &receipt["paths"];
    for (name, key) in [
        ("resource.toml", "SH171-resource.toml"),
        ("native-export.json", "SH171-model.json"),
        ("engineering.json", "SH171-engineering.json"),
        ("original-ownership.json", "SH171-ownership.json"),
        ("contract.toml", "SH171-R3.toml"),
    ] {
        require(
            pins[name]["sha256"] == sha(&files[key]) && pins[name]["bytes"] == files[key].len(),
            "archive file",
        )?;
    }
    let licence = stream::pin(
        &root().join(ASSET).join("LICENSE"),
        string(&pins["LICENSE"]["sha256"])?,
    )?;
    require(pins["LICENSE"]["bytes"] == licence.len(), "licence length")?;
    let ship = resource(
        &files
            .remove("SH171-resource.toml")
            .ok_or("missing resource")?,
    )?;
    let archive = exported(&files["SH171-model.json"], &ship["nativeDesign"])?;
    let old: Value = serde_json::from_slice(&files["SH171-engineering.json"])?;
    let owners: Value = serde_json::from_slice(&files["SH171-ownership.json"])?;
    let contract = model(&files["SH171-R3.toml"])?;
    require(
        [&ship, &archive, &old, &owners, &contract]
            .iter()
            .all(|v| v["id"] == "SH171")
            && archive["sourceSHA256"] == owners["geometrySHA256"]
            && old["detailedSourceSHA256"] == archive["sourceSHA256"]
            && old["componentSourceSHA256"] == pins["original-ownership.json"]["sha256"]
            && old["contractSHA256"] == pins["contract.toml"]["sha256"]
            && old["metresPerSourceUnitExact"] == "5/41"
            && num(&old["metresPerSourceUnit"])? == SCALE
            && num(&old["dryMassKilograms"])? == 40712.
            && string(&old["nativeQualification"])?.starts_with("UNRUN"),
        "inspection lineage",
    )?;
    require(
        contract["geometry"]["nativeFaceLimit"] == 512
            && ship["catalogue"]["playerFlyable"] == false
            && ship["catalogue"]["normalPurchaseEligible"] == false,
        "inspection policy",
    )?;
    let owners = owners["models"].clone();
    let mut groups: Vec<Group> = vec![];
    let mut faces = [vec![], vec![]];
    for (i, key) in KEYS.iter().enumerate() {
        let m = &ship[key];
        let mats = array(&m["materials"])?;
        require(
            (array(&m["vertices"])?.len(), array(&m["faces"])?.len())
                == [(82436, 162548), (39276, 76228)][i]
                && m["license"] == "MIT"
                && m["textures"] == json!([])
                && m["paletteName"] == "pearl-teal-organic"
                && mats.len() == 7
                && m["materials"] == ship["design"]["materials"]
                && mats
                    .iter()
                    .filter(|x| x["emissive"] == true)
                    .map(|x| &x["name"])
                    .eq(["bioluminescent gland"]),
            "palette or artwork",
        )?;
        let (lod, assign) = ownership(m, &owners[key]["parts"], i == 1)?;
        faces[i] = assign;
        if i == 0 {
            groups = lod;
        } else {
            for (g, other) in groups.iter_mut().zip(lod) {
                require(
                    g.name == other.name
                        && g.part == other.part
                        && g.points.len() + other.points.len() <= 5344,
                    "LOD support",
                )?;
                g.points.extend(other.points.into_iter().map(|j| j + 82436));
            }
        }
    }
    Ok(Source {
        ship,
        owners,
        receipt,
        groups,
        faces,
    })
}
type Fan = Vec<[usize; 3]>;
fn fans(groups: &[Group]) -> Result<(Vec<u8>, Vec<Fan>)> {
    let bytes = crate::geometry_history::historical_asset("assets/fleet/sh171/shield-fans.bin")?;
    require(sha(&bytes) == FANS, "changed authoring triangulation")?;
    require(
        &bytes[..8] == b"MDUSHLD1" && bytes[8..12] == (groups.len() as u32).to_le_bytes(),
        "shield format",
    )?;
    let mut data = &bytes[12..];
    let mut sets = vec![];
    for g in groups {
        let count = u32::from_le_bytes(data.get(..4).ok_or("short fan")?.try_into()?) as usize;
        require((4..=2 * g.points.len() - 4).contains(&count), "fan size")?;
        let (raw, rest) = data[4..].split_at_checked(count * 12).ok_or("short fan")?;
        data = rest;
        let lookup = g
            .points
            .iter()
            .enumerate()
            .map(|(i, &j)| (j, i))
            .collect::<BTreeMap<_, _>>();
        let mut faces = vec![];
        for face in raw.as_chunks::<12>().0 {
            let mut tri = [0; 3];
            for (idx, chunk) in tri.iter_mut().zip(face.as_chunks::<4>().0) {
                *idx = *lookup
                    .get(&(u32::from_le_bytes(*chunk) as usize))
                    .ok_or("foreign support point")?;
            }
            faces.push(tri);
        }
        closed(&faces)?;
        sets.push(faces);
    }
    require(data.is_empty(), "trailing support data")?;
    Ok((bytes, sets))
}
pub(super) fn build(check: bool) -> Result<()> {
    let src = load()?;
    let d = Mesh::new(&src.ship["design"], SCALE)?;
    let n = Mesh::new(&src.ship["nativeDesign"], SCALE)?;
    let (bytes, _) = fans(&src.groups)?;
    let base = root().join(ASSET);
    prepare::early::publish(
        &[
            (
                base.join("source.vertices"),
                geometry(&[&d, &n], "MDU171V1")?.0,
            ),
            (base.join("visual.bin"), d.visual("MEDUVIZ1", true, false)?),
            (base.join("shield-fans.bin"), bytes),
        ],
        check,
    )
}
pub(super) fn shield() -> Result<Vec<u8>> {
    stream::pin(&root().join(ASSET).join("shield-fans.bin"), FANS)?;
    let mut ties: BTreeMap<String, Vec<[i64; 5]>> =
        serde_json::from_str(include_str!("ties.json"))?;
    let src = load()?;
    let mut m = Mesh::new(&src.ship["design"], SCALE)?;
    m.points
        .extend(Mesh::new(&src.ship["nativeDesign"], SCALE)?.points);
    let (_, sets) = fans(&src.groups)?;
    let mut rows = vec![];
    let mut guards = vec![];
    let mut maximum = 0;
    for (g, faces) in src.groups.iter().zip(sets) {
        let pts: Vec<_> = g.points.iter().map(|&j| m.points[j]).collect();
        art::fit::certify(&pts, &faces)?;
        let part = &src.owners["design"]["parts"][g.part];
        let first = index(&part["faceStart"])?;
        let triangles: Vec<_> = m.triangles[first..first + index(&part["faceCount"])?]
            .iter()
            .map(|f| f.map(|j| m.points[j]))
            .collect();
        let tree = crate::search::Node::build(
            &mut triangles.iter().copied().enumerate().collect::<Vec<_>>(),
        );
        let fan: Vec<_> = faces.iter().map(|f| f.map(|j| pts[j])).collect();
        let bound = if let Some(choices) = ties.remove(&g.name) {
            require(
                choices
                    .iter()
                    .all(|r| r[0] == 0 && r[4] >= 0 && (r[4] as usize) < triangles.len()),
                "invalid nominee",
            )?;
            crate::upper::replay(&tree, &triangles, 500, &fan, &choices, 6)
        } else {
            crate::upper::millimetres(&tree, &triangles, 500, &fan)
        };
        maximum = maximum.max(bound);
        if g.part == 63 {
            let axis = from_fn(|i| {
                if i == 2 {
                    0.
                } else {
                    (pts.iter().map(|p| p[i]).sum::<f64>() * 1024. / pts.len() as f64)
                        .round_ties_even()
                }
            });
            let min = pts
                .iter()
                .map(|&p| dot(p, axis))
                .fold(f64::INFINITY, f64::min);
            let guard = ((min / norm(axis) - 0.02) * 1000.).floor() as i64 - 1;
            require(guard > 0, "closed crown sector")?;
            guards.push(guard);
        }
        rows.push(
            json!({"support":g.name,"triangles":faces.len(),"outerFitUpperMillimetres":bound}),
        );
    }
    require(ties.is_empty(), "unused support choices")?;
    let guard = *guards.iter().min().ok_or("missing crown")?;
    require(guards.len() == 16 && guard >= 5800, "crown sectors")?;
    archive::document(
        &json!({"sourceRevision":src.receipt["revision"],"shieldSha256":FANS,"scaleMetresPerSourceUnit":"5/41","roundingMillimetres":20,"groups":rows.len(),"allOriginalFacesShareShieldSupport":true,"eachFanRadialErrorLessThanMicrometres":1,"crownSectors":guards.len(),"crownAxisClearanceLowerMillimetres":guard,"maximumOuterFitUpperMillimetres":maximum,"supports":rows}),
    )
}
fn grouped(model: &Value, assignments: &[usize]) -> Result<Value> {
    let m = Mesh::new(model, 1.)?;
    let mut lookup = BTreeMap::new();
    let mut vertices = vec![];
    let mut triangles = vec![];
    let mut groups = vec![];
    for (face, &g) in m.triangles.iter().zip(assignments) {
        let ids = face.map(|i| {
            *lookup.entry((i, g)).or_insert_with(|| {
                groups.push(g);
                vertices.push(&model["vertices"][i]);
                vertices.len() - 1
            })
        });
        require(
            (0..3).all(|j| vertices[ids[j]] == &model["vertices"][face[j]]),
            "Studio corner",
        )?;
        triangles.push(ids);
    }
    require(
        vertices.len() <= 100_000 && triangles.len() == m.triangles.len(),
        "Studio geometry",
    )?;
    Ok(json!({"vertices":vertices,"triangles":triangles,"groups":groups}))
}
pub(super) fn definition() -> Result<Vec<u8>> {
    let src = load()?;
    let d = &src.ship["design"];
    let n = &src.ship["nativeDesign"];
    let (materials, _) = prepare::appearance(d)?;
    let maps = vec![json!({"uv":[[0.,0.],[0.,0.],[0.,0.]],"texture":null}); src.faces[0].len()];
    let hashes = src.receipt["paths"]
        .as_object()
        .ok_or("paths")?
        .iter()
        .map(|(k, v)| (k.clone(), v["sha256"].clone()))
        .collect::<serde_json::Map<_, _>>();
    let package = json!({"schema":2,"id":"SH171","name":"Medusa","metresPerUnit":SCALE,"roundingMetres":0.02,"detail":grouped(d,&src.faces[0])?,"native":grouped(n,&src.faces[1])?,"materials":materials,"faceMaterials":d["faceMaterials"],"nativeFaceMaterials":n["faceMaterials"],"faceTextures":maps,"engineering":null,"flight":{},"clearances":[],"provenance":{"scope":"archived mesh inspection","sourceId":"SH171","revision":src.receipt["revision"],"sourceHashes":hashes,"nativeFaceCount":src.faces[1].len(),"flightNativeFaceLimit":512,"license":fs::read_to_string(root().join(ASSET).join("LICENSE"))?}});
    let bytes = prepare::encode_line(&package)?;
    require(bytes.len() <= 64 * 1024 * 1024, "Studio package size")?;
    Ok(bytes)
}
pub(super) fn studio(path: &Path) -> Result<()> {
    let bytes = definition()?;
    fs::File::create_new(path)?.write_all(&bytes)?;
    Ok(())
}

// New triangulations are candidates. They never replace the published fan on replay.
pub(super) fn author(path: &Path) -> Result<()> {
    let src = load()?;
    let mut points = Mesh::new(&src.ship["design"], SCALE)?.points;
    points.extend(Mesh::new(&src.ship["nativeDesign"], SCALE)?.points);
    let mut bytes = b"MDUSHLD1".to_vec();
    bytes.extend(u32::try_from(src.groups.len())?.to_le_bytes());
    for group in src.groups {
        let local = group.points.iter().map(|&i| points[i]).collect::<Vec<_>>();
        let faces = crate::studio::surface::hull(&local)?;
        art::fit::certify(&local, &faces)?;
        bytes.extend(u32::try_from(faces.len())?.to_le_bytes());
        for f in faces {
            let mut ids = f.map(|i| group.points[i]);
            let first = (0..3).min_by_key(|&i| ids[i]).ok_or("empty triangle")?;
            ids.rotate_left(first);
            for id in ids {
                bytes.extend(u32::try_from(id)?.to_le_bytes());
            }
        }
    }
    fs::File::create_new(path)?.write_all(&bytes)?;
    Ok(())
}
