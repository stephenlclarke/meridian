//! Rebuild original fleet artefacts in the authored order. All eight outputs
//! are derived from authenticated input data before any file is replaced.
#[path = "rebuild.rs"]
pub(super) mod rebuild;
#[path = "supports.rs"]
mod supports;
use super::*;
pub(crate) mod early;
use crate::studio::definition::parse;
use serde_json::{Map, json};
use std::{io::Write, path::PathBuf};

fn read_json(p: &Path) -> Result<Value> {
    parse(&fs::read(p)?)
}
pub(crate) fn encode_line(v: &Value) -> Result<Vec<u8>> {
    use serde::Serialize;
    struct Decimal;
    impl serde_json::ser::Formatter for Decimal {
        fn write_f64<W: std::io::Write + ?Sized>(
            &mut self,
            out: &mut W,
            x: f64,
        ) -> std::io::Result<()> {
            if x != 0. && !(0.0001..1e16).contains(&x.abs()) {
                let s = format!("{x:e}");
                let (fraction, exp) = s
                    .split_once('e')
                    .ok_or_else(|| std::io::Error::other("missing exponent"))?;
                return write!(
                    out,
                    "{fraction}e{:+03}",
                    exp.parse::<i32>().map_err(std::io::Error::other)?
                );
            }
            serde_json::ser::Formatter::write_f64(&mut serde_json::ser::CompactFormatter, out, x)
        }
    }
    let mut bytes = Vec::new();
    v.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, Decimal,
    ))?;
    bytes.push(b'\n');
    Ok(bytes)
}
pub(super) fn inputs(base: &Path, dir: &Path, profile: &Value) -> Result<Outputs> {
    let frozen = read_json(&dir.join("FROZEN-SOURCES.json"))?;
    let hashes = profile["hashes"].as_object().ok_or("missing hashes")?;
    if frozen["revision"] != profile["revision"]
        || frozen["paths"]
            .as_object()
            .is_none_or(|p| p.len() != hashes.len())
    {
        return Err("changed source inventory".into());
    }
    let mut files = Outputs::new();
    for (name, digest) in hashes {
        let path = if name.starts_with("LEGACY-")
            || matches!(
                name.as_str(),
                "ORIGINAL-OWNERSHIP.json"
                    | "CREATOR-BLUEPRINT.json"
                    | "SOURCE-COMPONENTS-MAP.json"
                    | "decimal80-record.json"
            ) {
            dir.join(name)
        } else if name.ends_with(".rgba") {
            root().join("assets/fleet/sh001").join(name)
        } else {
            base.join(name)
        };
        let data = if name.ends_with(".py.txt") {
            crate::geometry_history::historical_asset(&format!(
                "integration/{}/{name}",
                string(&profile["folder"])?
            ))?
        } else {
            fs::read(&path)?
        };
        let pin = &frozen["paths"][name];
        if sha(&data) != string(digest)?
            || &pin["sha256"] != digest
            || data.len() != index(&pin["bytes"])?
        {
            return Err(format!("source changed {}", path.display()).into());
        }
        files.insert(name.to_owned(), data);
    }
    Ok(files)
}

pub(super) fn scale(profile: &Value) -> Result<f64> {
    match profile.get("ratio") {
        None => Ok(1.),
        Some(r) => Ok(num(&r[0])? / num(&r[1])?),
    }
}
fn validate(id: &str, profile: &Value, files: &Outputs, source: &Value) -> Result<Value> {
    let contract = model(&files["contract.toml"])?;
    let archive = parse(&files["native-export.json"])?;
    let finite = parse(&files["finite-dry-source.json"])?;
    let native = &source["nativeDesign"];
    for doc in [source, &contract, &archive] {
        if doc["id"] != id {
            return Err("source identity mismatch".into());
        }
    }
    if *native != archive["nativeDesign"]
        || (profile["ratio"].is_null() && archive["coordinateUnits"] != "metres")
        || archive["sourceSHA256"] != contract["source"]["geometrySHA256"]
        || contract["geometry"]["nativeFaceLimit"] != 512
        || (profile["derived"].is_null() && array(&native["faces"])?.len() > 512)
    {
        return Err("invalid native mesh or units".into());
    }
    for mesh in [&source["design"], native] {
        let maps = array(&mesh["textures"])?
            .iter()
            .map(|t| string(&t["asset"]))
            .collect::<Result<Vec<_>>>()?;
        if mesh["paletteName"] != profile["palette"]
            || mesh["license"] != "MIT"
            || mesh["appearanceLicense"] != "MIT"
            || maps
                != [
                    "l337-patrol-diffuse",
                    "l337-strike-diffuse",
                    "l337-service-details",
                ]
        {
            return Err("invalid palette, licence or maps".into());
        }
    }
    if profile["access"] == "never"
        && (source["catalogue"]["playerFlyable"] != false
            || source["catalogue"]["normalPurchaseEligible"] != false
            || source["catalogue"]["purchasePolicy"] != "never"
            || contract["access"]["playerFlyable"] != false
            || contract["access"]["purchasePolicy"] != "never")
    {
        return Err("changed original access".into());
    }
    if profile["access"] == true {
        let cat = &source["catalogue"];
        let access = &contract["access"];
        if cat["playerFlyable"] != false
            || cat["normalPurchaseEligible"] != false
            || cat["purchasePolicy"] != "pendingFabrication"
            || access["playerFlyable"] != true
            || access["purchasePolicy"] != "blueprintFabrication"
            || num(&finite["metresPerSourceUnit"])? != scale(profile)?
            || finite["coordinateUnits"] != "metres"
        {
            return Err("original access or calibration changed".into());
        }
    }
    if profile["relative"] == true || id == "SH104" {
        let ratio = format!("{}/{}", profile["ratio"][0], profile["ratio"][1]);
        let doc = if id == "SH104" {
            parse(&files["engineering.json"])?
        } else {
            finite.clone()
        };
        if doc["metresPerSourceUnitExact"] != ratio
            || num(&finite["metresPerSourceUnit"])? != scale(profile)?
        {
            return Err("changed calibration".into());
        }
    }
    let dry = &finite["emptyDryReference"];
    if num(&dry["massKg"])? != num(&profile["mass"])?
        || num(&parse(&files["engineering.json"])?["dryMassKilograms"])? != num(&dry["massKg"])?
        || dry["id"] != profile["reference"]
    {
        return Err("wrong dry reference".into());
    }
    Ok(dry.clone())
}

pub(super) fn leader(parent: &[usize], mut i: usize) -> usize {
    while parent[i] != i {
        i = parent[i]
    }
    i
}
pub(super) fn assign(
    mesh: &Mesh,
    labels: &[&str],
    slots: &[&str],
    levels: &Value,
) -> Result<Vec<u8>> {
    if levels != &json!([mesh.points.len(), mesh.triangles.len(), labels.len()]) {
        return Err("changed mesh counts".into());
    }
    let mut parent: Vec<_> = (0..mesh.points.len()).collect();
    for &[a, b, c] in &mesh.triangles {
        let x = leader(&parent, a);
        for i in [b, c] {
            let y = leader(&parent, i);
            parent[y] = x;
        }
    }
    let mut components = BTreeMap::new();
    let mut membership = vec![];
    for i in 0..parent.len() {
        let next = components.len();
        let slot = *components.entry(leader(&parent, i)).or_insert(next);
        let name = labels.get(slot).ok_or("too many components")?;
        membership.push(u8::try_from(
            slots
                .iter()
                .position(|s| s == name)
                .ok_or("missing support")?,
        )?);
    }
    if components.len() != labels.len()
        || mesh
            .triangles
            .iter()
            .any(|&[a, b, c]| membership[a] != membership[b] || membership[a] != membership[c])
    {
        return Err("invalid original component".into());
    }
    Ok(membership)
}
fn check_fan(fan: &Value, slots: &[&str], groups: &[u8]) -> Result<()> {
    let parts = fan.as_object().ok_or("missing fan")?;
    if !parts.keys().map(String::as_str).eq(slots.iter().copied()) {
        return Err("fan order changed".into());
    }
    for (i, faces) in parts.values().enumerate() {
        for triangle in array(faces)? {
            for k in face(triangle, groups.len())? {
                if usize::from(groups[k]) != i {
                    return Err("support fan crosses groups".into());
                }
            }
        }
    }
    Ok(())
}
pub(super) fn probes(routes: &Value) -> Result<Vec<Value>> {
    sized_probes(routes, |_| 0.1)
}
pub(super) fn sized_probes(routes: &Value, radius: impl Fn(&str) -> f64) -> Result<Vec<Value>> {
    let mut probes = vec![];
    for row in array(routes)? {
        let radius = radius(string(&row["name"])?);
        if num(&row["clearanceMillimetres"])? <= radius * 1000. {
            return Err("insufficient clearance".into());
        }
        let corners = array(&row["triangle"])?
            .iter()
            .map(point)
            .collect::<Result<Vec<_>>>()?;
        if corners.len() != 3 {
            return Err("expected probe triangle".into());
        }
        let mut start = [0.; 3];
        for (i, v) in start.iter_mut().enumerate() {
            // Sum the exact dyadic values and only round the final sum.
            let sum = corners
                .iter()
                .map(|p| Rational::from_float(p[i]))
                .collect::<Option<Vec<_>>>()
                .ok_or("invalid coordinate")?
                .into_iter()
                .sum::<Rational>();
            *v = sum.to_f64().ok_or("invalid centre")? / 3.;
        }
        let end = sub(start, point(&row["travel"])?);
        probes.push(json!({"name":row["name"],"start":start,"end":end,"radiusMetres":radius}));
    }
    Ok(probes)
}
pub(super) fn appearance(detail: &Value) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut materials = vec![];
    for item in array(&detail["materials"])? {
        let c = index(&item["colour"])?;
        materials.push(json!({"name":item["name"],"rgb":[c>>24&255,c>>16&255,c>>8&255],"alpha":c&255,"emissive":item["emissive"]}));
    }
    let mut maps = vec![];
    for uv in array(&detail["faceTextures"])? {
        let t = uv["texture"].as_i64().ok_or("missing texture")?;
        let name = if t < 0 {
            Value::Null
        } else {
            detail["textures"][usize::try_from(t)?]["asset"].clone()
        };
        maps.push(json!({"uv":uv["uv"],"texture":name}));
    }
    Ok((materials, maps))
}
pub(super) fn pins(outputs: &[(String, Vec<u8>)]) -> Value {
    Value::Object(
        outputs
            .iter()
            .map(|(k, v)| (k.clone(), json!({"bytes":v.len(),"sha256":sha(v)})))
            .collect::<Map<_, _>>(),
    )
}
type Products = Vec<(String, Vec<u8>)>;

struct Source {
    files: Outputs,
    resource: Value,
    dry: Value,
    candidate: Option<(Value, Value)>,
}
fn source(key: &str, base: &Path, dir: &Path, p: &Value) -> Result<Source> {
    let files = inputs(base, dir, p)?;
    let resource = model(&files["resource.toml"])?;
    let id = key.to_ascii_uppercase();
    let dry = validate(&id, p, &files, &resource)?;

    let candidate = p
        .get("derived")
        .map(|pins| -> Result<(Value, Value)> {
            let ownership = read(
                &dir.join("ORIGINAL-OWNERSHIP.json"),
                string(&pins["ORIGINAL-OWNERSHIP.json"])?,
            )?;
            let record = read(
                &base.join("GENERATED-COLLISION.json"),
                string(&pins["GENERATED-COLLISION.json"])?,
            )?;
            if let Some(sha) = pins.get("ARCHIVED-COLLISION.json") {
                read(&dir.join("ARCHIVED-COLLISION.json"), string(sha)?)?;
            }
            let model = &record["nativeCandidate"];
            if ownership["id"] != id
                || record["id"] != id
                || record["r3SHA256"] != p["hashes"]["contract.toml"]
                || record["originalSourceSHA256"]
                    != parse(&files["native-export.json"])?["sourceSHA256"]
                || array(&model["faces"])?.len() > 512
                || ["textures", "materials", "paletteName"]
                    .iter()
                    .any(|k| model[*k] != resource["nativeDesign"][*k])
            {
                return Err("wrong original candidate identity, materials or texture maps".into());
            }
            Ok((ownership, record))
        })
        .transpose()?;

    Ok(Source {
        files,
        resource,
        dry,
        candidate,
    })
}
fn check_local_fan(
    fan: &Value,
    names: &[String],
    rows: &[supports::Row],
    width: usize,
) -> Result<()> {
    let parts = fan.as_object().ok_or("missing candidate fan")?;
    if !parts.keys().eq(names) {
        return Err("changed candidate fan names".into());
    }
    for (slot, faces) in parts.values().enumerate() {
        for f in array(faces)? {
            for i in face(f, rows.len())? {
                if !rows[i][..width].contains(&(slot as u8)) {
                    return Err("candidate fan crosses groups".into());
                }
            }
        }
    }
    Ok(())
}
type Membership<'a> = (Vec<&'a str>, Vec<u8>, Vec<u8>);
pub(super) fn assign_levels<'a>(
    detail: &Mesh,
    native: &Mesh,
    p: &'a Value,
) -> Result<Membership<'a>> {
    let labels = array(&p["labels"])?
        .iter()
        .map(string)
        .collect::<Result<Vec<_>>>()?;
    let low = array(&p["native"])?
        .iter()
        .map(|x| {
            labels
                .get(index(x)?)
                .copied()
                .ok_or_else(|| "invalid native component".into())
        })
        .collect::<Result<Vec<_>>>()?;
    let mut slots = vec![];
    for &name in &labels {
        if !slots.contains(&name) {
            slots.push(name);
        }
    }
    if slots.len() != index(&p["groups"])? {
        return Err("changed slot count".into());
    }
    let a = assign(detail, &labels, &slots, &p["levels"]["detailed"])?;
    let b = assign(native, &low, &slots, &p["levels"]["native"])?;
    Ok((slots, a, b))
}
fn streams(key: &str, member_file: &str, groups: Vec<u8>, pieces: Vec<u8>) -> Result<Products> {
    let recipes: Value = serde_json::from_str(include_str!("../../fleet.json"))?;
    let mut raw = process(key, &recipes[key])?;
    let mut take = |name: &str| raw.remove(name).ok_or_else(|| format!("missing {name}"));
    Ok(vec![
        ("source.vertices".into(), take("source.vertices")?),
        ("source-triangles.bin".into(), take("source-triangles.bin")?),
        (member_file.into(), groups),
        ("PIECES.json".into(), pieces),
        ("visual.bin".into(), take("visual.bin")?),
        ("native-visual.bin".into(), take("native-visual.bin")?),
    ])
}
fn generate(key: &str, base: &Path, dir: &Path, p: &Value) -> Result<Products> {
    let Source {
        files,
        resource,
        dry,
        candidate,
    } = source(key, base, dir, p)?;
    let id = key.to_ascii_uppercase();
    let factor = scale(p)?;
    let detail = Mesh::new(&resource["design"], factor)?;
    let native = Mesh::new(&resource["nativeDesign"], factor)?;
    let mut extra = None;
    let (names, groups, a, b, member_file) = if let Some((owner, record)) = &candidate {
        let model = Mesh::new(&record["nativeCandidate"], factor)?;
        let src = &owner["models"];
        let (names, levels) = supports::build(
            key,
            [&detail, &native, &model],
            [
                &src["design"]["parts"],
                &src["nativeDesign"]["parts"],
                &record["parts"],
            ],
            p,
        )?;
        let width = index(&p["width"])?;
        if !(1..=2).contains(&width) {
            return Err("invalid membership width".into());
        }
        let rows = levels.iter().flatten().copied().collect::<Vec<_>>();
        let fan = read_json(&dir.join("SUPPORT-FAN.json"))?;
        check_local_fan(&fan, &names, &rows, width)?;
        let groups = rows
            .iter()
            .flat_map(|row| row[..width].iter().copied())
            .collect();
        (
            names,
            groups,
            supports::studio(&detail, &levels[0], width)?,
            supports::studio(&model, &levels[2], width)?,
            string(&p["members"])?,
        )
    } else {
        let (slots, a, b) = if p["relative"] == true {
            let owner = parse(&files["ORIGINAL-OWNERSHIP.json"])?;
            supports::original(key, [&detail, &native], &owner["models"], p)?
        } else {
            let (slots, a, b) = assign_levels(&detail, &native, p)?;
            if let Some(pin) = p.get("ownership") {
                let owner = read(&dir.join("ORIGINAL-OWNERSHIP.json"), string(pin)?)?;
                if owner["id"] != id {
                    return Err("invalid owner".into());
                }
                for (lod, assignment) in [("design", &a), ("nativeDesign", &b)] {
                    let mut j = 0;
                    for (i, row) in array(&owner["models"][lod]["parts"])?.iter().enumerate() {
                        let end = j + index(&row["vertexCount"])?;
                        if index(&row["vertexStart"])? != j
                            || assignment.get(j..end).is_none_or(|slice| {
                                slice.is_empty() || slice.iter().any(|&v| v as usize != i)
                            })
                        {
                            return Err("wrong creator range".into());
                        }
                        j = end;
                    }
                    if j != assignment.len() {
                        return Err("incomplete creator range".into());
                    }
                }
            }
            (
                slots.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                a,
                b,
            )
        };
        let separate = p["separate"] == true;
        if p.get("collars").is_some() && !separate {
            let supports::Partition { names, rows } =
                supports::partition(key, &slots, [(&detail, &a), (&native, &b)], p)?;
            check_local_fan(&read_json(&dir.join("SUPPORT-FAN.json"))?, &names, &rows, 2)?;
            let member_file = if key == "sh091" {
                "collision-piece-membership.bin"
            } else {
                "source-piece-membership.bin"
            };
            (
                names,
                rows.iter().flatten().copied().collect(),
                supports::studio(&detail, &rows[..a.len()], 2)?,
                supports::studio(&native, &rows[a.len()..], 2)?,
                member_file,
            )
        } else {
            if separate {
                extra = Some(supports::partition(
                    key,
                    &slots,
                    [(&detail, &a), (&native, &b)],
                    p,
                )?);
            }
            let groups = [&a[..], &b[..]].concat();
            check_fan(
                &read_json(&dir.join("SUPPORT-FAN.json"))?,
                &slots.iter().map(String::as_str).collect::<Vec<_>>(),
                &groups,
            )?;
            let mesh = |m: &Mesh, members: &[u8]| json!({"vertices":if p.get("ownership").is_some(){json!(m.points)}else{m.source["vertices"].clone()},"triangles":m.source["faces"],"groups":members});
            (
                slots,
                groups,
                mesh(&detail, &a),
                mesh(&native, &b),
                "source-piece-membership.bin",
            )
        }
    };
    let mut out = streams(
        key,
        member_file,
        groups,
        encode_line(&json!({"pieces":names,"roundingMetres":0.02}))?,
    )?;
    let (materials, maps) = appearance(detail.source)?;
    let inertia = array(&dry["inertiaAboutCentreOfMassKgM2"])?;
    if inertia.len() != 9 {
        return Err("wrong inertia size".into());
    }
    let mut studio = json!({
       "schema":1,"id":id,"name":p["name"],"metresPerUnit":1,"roundingMetres":0.02,
       "detail":a,"native":b,"materials":materials,
       "faceMaterials":detail.source["faceMaterials"],"faceTextures":maps,
       "engineering":{"massKg":dry["massKg"],"centerOfMass":dry["centreMetres"],"inertia":inertia.chunks(3).collect::<Vec<_>>()},
       "flight":{"maxSpeed":resource["game"]["speed"]},
       "clearances":probes(&read_json(&dir.join("CONTACT-CANDIDATE.json"))?)?,
       "provenance":{"sourceId":id,"revision":p["revision"],"sourceHashes":p["hashes"],"derivedHashes":pins(&out),
         "engineeringReference":dry["id"],"license":std::str::from_utf8(&files["LICENSE"])?,"originalMetresPerUnit":if p.get("ratio").is_some(){json!(factor)}else{json!(1)},"scope":"catalogue inspection only"}
    });
    if p["relative"] == true {
        studio["metresPerUnit"] = json!(factor);
        let provenance = studio["provenance"]
            .as_object_mut()
            .ok_or("missing provenance")?;
        provenance.shift_remove("originalMetresPerUnit");
        provenance.shift_insert(
            provenance.len() - 1,
            "originalScaleRatio".to_string(),
            p["ratio"].clone(),
        );
    }
    out.push((string(&p["studio"])?.to_owned(), encode_line(&studio)?));
    if let Some(extra) = extra {
        let pieces = (
            "COLLISION-PIECES.json".into(),
            encode_line(&json!({"pieces":extra.names,"roundingMetres":0.02}))?,
        );
        let packed = (
            "collision-piece-membership.bin".into(),
            extra.rows.into_iter().flatten().collect(),
        );
        if key == "sh055" {
            out.extend([packed, pieces])
        } else {
            out.extend([pieces, packed])
        }
    }
    let summary = if let Some(derived) = p["derived"].as_object() {
        let mut sources = p["hashes"].clone();
        sources
            .as_object_mut()
            .ok_or("missing source hashes")?
            .extend(derived.clone());
        let mut output = json!({"id":id,"name":p["name"],"sourceScaleRatio":p["ratio"],"revision":p["revision"],"references":p["levels"],"nativeFaceLimit":512,"groups":names.len()});
        match key {
            "sh086" | "sh088" | "sh089" => output["dualMembershipVertices"] = p["seams"].clone(),
            "sh098" => {
                output["dualMembershipVertices"] = p["seams"].clone();
                output["collarSpansPerRing"] = json!(8);
            }
            "sh105" | "sh106" => {
                output["dualMembershipVertices"] = p["seams"].clone();
                output["loopSpans"] = json!(24);
            }
            _ => {}
        }
        output["roundingMetres"] = json!(0.02);
        output["pins"] = sources;
        output["outputs"] = pins(&out);
        output
    } else if p["relative"] == true {
        json!({"id":id,"name":p["name"],"sourceUnits":"relative","originalScaleRatio":p["ratio"],"revision":p["revision"],"references":p["levels"],"nativeFaceLimit":512,"groups":names.len(),"roundingMetres":0.02,"pins":p["hashes"],"outputs":pins(&out)})
    } else if let Some(pin) = p.get("ownership") {
        let mut hashes = p["hashes"].clone();
        hashes["ORIGINAL-OWNERSHIP.json"] = pin.clone();
        json!({"id":id,"name":p["name"],"sourceScaleRatio":p["ratio"],"revision":p["revision"],"references":p["levels"],"nativeFaceLimit":512,"groups":names.len(),"roundingMetres":0.02,"pins":hashes,"outputs":pins(&out)})
    } else if p.get("collars").is_some() {
        let mut summary = json!({"id":id,"name":p["name"],"sourceUnits":"metres","revision":p["revision"],"references":p["levels"],"nativeFaceLimit":512});
        if p["separate"] == true {
            summary["artworkGroups"] = p["groups"].clone();
            summary["collisionGroups"] = p["supports"].clone();
        } else {
            summary["groups"] = p["supports"].clone();
            if key != "sh091" {
                summary["collarCountEachLevel"] = json!(array(&p["collars"])?.len());
            }
            summary["dualMembershipVertices"] = p["seams"].clone();
        }
        summary["roundingMetres"] = json!(0.02);
        summary["pins"] = p["hashes"].clone();
        summary["outputs"] = pins(&out);
        summary
    } else {
        json!({"id":id,"name":p["name"],"sourceUnits":"metres","revision":p["revision"],"references":p["levels"],
       "nativeFaceLimit":512,"groups":names.len(),"roundingMetres":0.02,"pins":p["hashes"],"outputs":pins(&out)})
    };
    out.push(("SOURCE-GEOMETRY.json".into(), encode_line(&summary)?));
    Ok(out)
}

pub(super) fn validate_path(path: &Path) -> Result<()> {
    let dir = path.parent().ok_or("missing destination directory")?;
    if !dir.is_dir() || dir.canonicalize()? != dir {
        return Err("redirected asset directory".into());
    }
    match path.symlink_metadata() {
        Ok(st) if st.is_file() => Ok(()),
        Ok(_) => Err("irregular asset destination".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    replace_with(path, |out| out.write_all(bytes))
}
fn replace_with(
    path: &Path,
    writer: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
) -> Result<()> {
    validate_path(path)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("missing directory")?)?;
    writer(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    if path.try_exists()? {
        let mode = fs::metadata(path)?.permissions();
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            fs::Permissions::from_mode(mode.mode() & 0o777)
        };
        tmp.as_file().set_permissions(mode)?;
    }
    tmp.persist(path)?;
    Ok(())
}

fn execute(key: &str, p: &Value, check: bool) -> Result<()> {
    let base = root().join("assets/fleet").join(key);
    let dir = root().join("integration").join(string(&p["folder"])?);
    let files = generate(key, &base, &dir, p)?;
    let dest = |name: &str| -> PathBuf {
        if name == p["studio"] {
            dir.join(name)
        } else {
            base.join(name)
        }
    };
    for (name, _) in &files {
        validate_path(&dest(name))?;
    }
    for (name, data) in files {
        let path = dest(&name);
        if check {
            let expected = fs::read(&path)?;
            if data != expected {
                let diff = data
                    .iter()
                    .zip(&expected)
                    .position(|(x, y)| x != y)
                    .unwrap_or(data.len().min(expected.len()));
                return Err(format!(
                    "{key} {name} byte {diff} actual {:?} expected {:?}",
                    String::from_utf8_lossy(&data[diff..(diff + 70).min(data.len())]),
                    String::from_utf8_lossy(&expected[diff..(diff + 70).min(expected.len())])
                )
                .into());
            }
        } else {
            replace(&path, &data)?;
        }
    }
    Ok(())
}
pub fn profiles() -> Result<Value> {
    parse(include_bytes!("profiles.json"))
}
pub fn run(args: &[String]) -> Result<()> {
    let profiles = profiles()?;
    match args {
        [key, flag] if flag == "--rebuild" && profiles.get(key).is_some() => {
            rebuild::run(key, &profiles[key])
        }
        [key, flag] if flag == "--rebuild-source" && profiles.get(key).is_some() => {
            let p = &profiles[key];
            let base = root().join("assets/fleet").join(key);
            let dir = root().join("integration").join(string(&p["folder"])?);
            let s = source(key, &base, &dir, p)?;
            let (owner, _) = s.candidate.ok_or("no source selection for this model")?;
            std::io::stdout().lock().write_all(&encode_line(&json!([
                s.resource["nativeDesign"],
                owner["models"]["nativeDesign"]["parts"]
            ]))?)?;
            Ok(())
        }
        [flag] if flag == "--check" => {
            for (key, p) in profiles.as_object().ok_or("invalid profile")? {
                execute(key, p, true)?;
                println!("verified {key}");
            }
            Ok(())
        }
        [key] | [key, _]
            if profiles.get(key).is_some() && args.get(1).is_none_or(|s| s == "--check") =>
        {
            execute(key, &profiles[key], args.len() == 2)
        }
        _ => Err("expected prepare [shNNN] [--check]".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_probe_sum_and_exponents() -> Result<()> {
        let routes = json!([{"name":"axis","triangle":[[1e20,0.,0.],[3.,0.,0.],[-1e20,0.,0.]],"travel":[1.,0.,0.],"clearanceMillimetres":101}]);
        let items = probes(&routes)?;
        assert_eq!(items[0]["start"], json!([1., 0., 0.]));
        assert_eq!(items[0]["end"], json!([0., 0., 0.]));
        assert_eq!(
            encode_line(&json!([0.0000264, 0.0001, -0.0]))?,
            b"[2.64e-05,0.0001,-0.0]\n"
        );
        Ok(())
    }
    #[test]
    fn reject_changed_fan_partition_or_order() -> Result<()> {
        let slots = ["wing", "hull"];
        let groups = [0, 0, 0, 1, 1, 1];
        check_fan(&json!({"wing":[[0,1,2]],"hull":[[3,4,5]]}), &slots, &groups)?;
        for other in [
            json!({"hull":[[3,4,5]],"wing":[[0,1,2]]}),
            json!({"wing":[[0,1,3]],"hull":[[3,4,5]]}),
            json!({"wing":[[0,2,6]],"hull":[]}),
        ] {
            assert!(check_fan(&other, &slots, &groups).is_err());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn replacement_refuses_redirection_and_never_writes_through_a_link() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let other = base.join("other");
        let target = base.join("stream");
        fs::write(&other, b"original")?;
        fs::hard_link(&other, &target)?;
        replace(&target, b"new")?;
        assert_eq!(fs::read(&other)?, b"original");
        assert_eq!(fs::read(&target)?, b"new");
        fs::remove_file(&target)?;
        std::os::unix::fs::symlink(&other, &target)?;
        assert!(replace(&target, b"wrong").is_err());
        assert_eq!(fs::read(&other)?, b"original");
        Ok(())
    }
}
