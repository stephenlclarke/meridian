//! SH019 retains the metre-scale source and splits only the service loop.
use super::*;
use std::path::PathBuf;
mod support;
#[cfg(test)]
mod tests;
const DESIGN: &str = "56172839f14cc1aca09814de34d181b98832e87e071130d0c4c930a760d66944";
const REV: &str = "a11fe16924d87d06021816f9037952afcbac08db";
const MANIFEST: &str = "23cc2f3e72c5ae4142046c0b64cc357ec46a4924dc7f5dd4899b71cad2fe67c5";
type Files = BTreeMap<String, Vec<u8>>;
fn pin(b: &[u8]) -> Value {
    json!({"bytes":b.len(),"sha256":sha(b)})
}
fn spec() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("gazelle/spec.json"))?)
}
fn base() -> PathBuf {
    root().join("assets/fleet/sh019")
}
fn inputs(
    p: &Value,
    mut read: impl FnMut(&str, &str) -> Result<Vec<u8>>,
) -> Result<(Files, Value)> {
    let mut files = Files::new();
    let mut legacy = json!({});
    for (key, v) in p["inputs"].as_object().ok_or("pins")? {
        let b = read(key, string(&v[0])?)?;
        if sha(&b) != v[1] {
            return Err(format!("changed SH019 source {key}").into());
        }
        legacy[key] = json!({"path":v[0],"bytes":b.len(),"sha256":v[1]});
        files.insert(key.clone(), b);
    }
    Ok((files, legacy))
}
fn source(files: &Files, p: &Value) -> Result<Value> {
    let r = model(&files["resource.toml"])?;
    let c = model(&files["contract.toml"])?;
    let n: Value = serde_json::from_slice(&files["native-source.json"])?;
    let ix: Value = serde_json::from_slice(&files["native-export-manifest.json"])?;
    let path = "fleet-completion-20261019/batch-01-native-lod/SH019-design.toml";
    let selected = array(&ix["models"])?.iter().filter(|x| x["id"] == "SH019");
    let mut expected =
        json!({"id":"SH019","file":"SH019.json","sourcePath":path,"sourceSHA256":DESIGN});
    expected["sha256"] = p["inputs"]["native-source.json"][1].clone();
    expected["bytes"] = json!(files["native-source.json"].len());
    if !selected.eq([&expected])
        || [&r, &c, &n].iter().any(|s| s["id"] != "SH019")
        || r["name"] != "Gazelle Explorer"
        || c["name"] != r["name"]
        || c["source"]["geometryFile"] != path
        || n["sourcePath"] != path
        || n["sourceSHA256"] != DESIGN
        || c["source"]["geometrySHA256"] != DESIGN
        || n["coordinateUnits"] != "metres"
        || r["nativeDesign"] != n["nativeDesign"]
        || c["geometry"]["nativeFaceLimit"] != 512
        || num(&c["performance"]["maxSpeed"])? != 43.
    {
        return Err("changed Gazelle authority".into());
    }
    let physical = std::str::from_utf8(&files["legacy-physical-contract.swift"])?;
    let block = physical
        .split_once("private static func calibrationCase6(")
        .and_then(|(_, s)| s.split_once("private static func calibrationCase7("))
        .ok_or("calibration missing")?
        .0;
    let activation = std::str::from_utf8(&files["legacy-activation.swift"])?;
    let reg = std::str::from_utf8(&files["legacy-registrations.swift"])?;
    if ![
        "metresPerSourceUnit = 1",
        DESIGN,
        string(&p["inputs"]["contract.toml"][1])?,
    ]
    .iter()
    .all(|s| block.contains(s))
        || ![
            "id = \"SH019\"",
            "physical.metresPerSourceUnit == 1",
            "physical.model.coordinateUnits == \"metres\"",
        ]
        .iter()
        .all(|s| activation.contains(s))
        || !std::str::from_utf8(&files["legacy-appearance.swift"])?
            .contains("guard mapping.texture != -1 else { return nil }")
        || files.iter().any(|(k, v)| {
            k.ends_with("registrations.swift") && v.windows(7).any(|s| s == b"\"SH019\"")
        })
        || ![
            "declaredMetreRegistrations",
            "relativeRegistrations",
            "larvaalMetreRegistrations",
            "baselineRegistrations",
        ]
        .iter()
        .all(|key| reg.contains(key))
    {
        return Err("calibration or registration changed".into());
    }
    Ok(r)
}
fn textures(r: &Value) -> Result<Value> {
    let doc = read(
        &root().join("assets/fleet/sh001/TEXTURE-SOURCE.json"),
        "96c4c9699b81f50be5a8aefeeca74a6e4870e0bb981d1cd33a9ff2921cd2bd3c",
    )?;
    let mut out = json!({});
    for t in array(&r["design"]["textures"])? {
        let a = array(&doc["assets"])?
            .iter()
            .find(|a| a["id"] == t["asset"])
            .ok_or("missing map")?;
        let name = string(&a["rgbaFile"])?;
        let path = format!("assets/fleet/sh001/{name}");
        let mut entry = pin(&fs::read(root().join(&path))?);
        if entry["bytes"] != 4 * index(&a["width"])? * index(&a["height"])?
            || entry["sha256"] != a["rgbaSHA256"]
        {
            return Err("texture changed".into());
        }
        entry["source"] = json!(format!(
            "Sources/L337Core/Resources/OriginalShipTextures/{name}"
        ));
        entry["license"] = a["license"].clone();
        out[path] = entry;
    }
    Ok(out)
}
fn build(p: &Value, files: &Files, legacy: Value) -> Result<Files> {
    let r = source(files, p)?;
    let d = Mesh::new(&r["design"], 1.)?;
    let n = Mesh::new(&r["nativeDesign"], 1.)?;
    let (vertices, triangles) = geometry(&[&d, &n], "MSH019V1")?;
    let mut raw = vec![
        ("source.vertices", vertices),
        ("source-triangles.bin", triangles),
    ];
    let (detail, native) = support::encode(p, [&d, &n], &mut raw)?;
    raw.push(("visual.bin", d.visual("SH019VZ1", false, true)?));
    let mut encoded = json!({});
    let mut results = Files::new();
    for (k, b) in raw {
        encoded[k] = pin(&b);
        results.insert(k.into(), b);
    }
    let manifest = json!({"id":"SH019","legacyRevision":REV,"originalDesignSHA256":DESIGN,"metresPerSourceUnit":"1","axes":"+Z forward, +Y up; original origin","detailed":detail,"nativeCandidate":native,"physicalAuthority":{"status":"AUTHORED_METRE_GEOMETRY_ONLY_NO_REGISTERED_ENGINEERING","dryMassKg":null,"centreOfMassMetres":null,"inertiaKgM2":null},"collision":{"pieces":37,"roundingMetres":0.02,"supportPoints":[3104,204],"scope":"Source-local rounded convex supports. Eight separate loop sectors duplicate only canonical seam points in support stream; original geometry/indices unchanged."},"legacyInputs":legacy,"encoded":encoded,"sharedTextures":textures(&r)?,"appearance":{"detailedUntexturedFaces":1216,"nativeUntexturedFaces":16,"originalNoMap":-1,"packedNoMapSentinel":3,"scope":"Source glazing and emitter face colour without a diffuse map; source UV fields retained."}});
    let bytes = format!("{manifest:#}\n").into_bytes();
    if sha(&bytes) != MANIFEST {
        return Err("Gazelle manifest mismatch".into());
    }
    results.insert("MANIFEST.json".into(), bytes);
    Ok(results)
}
pub(crate) fn run(flags: &[String]) -> Result<()> {
    let db = match flags {
        [check] if check == "--check" => None,
        [flag, path] if flag == "--legacy-repo" => {
            Some(crate::local::Repository::open(Path::new(path))?)
        }
        _ => return Err("early sh019 --check | --legacy-repo DIR".into()),
    };
    let dir = base().canonicalize()?;
    let p = spec()?;
    let (mut files, legacy) = inputs(&p, |name, path| {
        Ok(if let Some(repo) = &db {
            repo.blob(REV, path)?
        } else {
            fs::read(dir.join(name))?
        })
    })?;
    files.extend(build(&p, &files, legacy)?);
    let entries = files
        .into_iter()
        .map(|(k, b)| (dir.join(k), b))
        .collect::<Vec<_>>();
    prepare::early::publish(&entries, db.is_none())
}
