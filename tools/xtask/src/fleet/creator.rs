//! Calibrated creator-owned hulls. Authenticate both LODs, the original
//! ownership tables and physical authority before staging any file.
use super::*;
use crate::studio::definition::parse;
use serde_json::{Map, json};
use std::{collections::BTreeSet, process::Command};
mod candidate;
mod partition;

fn policies() -> Result<Value> {
    parse(include_bytes!("creator/policies.json"))
}
fn document(v: Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(&v)?;
    bytes.push(b'\n');
    Ok(bytes)
}
fn pin(v: &[u8]) -> Value {
    json!({"bytes":v.len(),"sha256":sha(v)})
}
fn object(v: &Value) -> Result<&Map<String, Value>> {
    v.as_object().ok_or("expected object".into())
}
fn provenance(files: &Outputs, pins: &Value) -> Result<Value> {
    let mut items = json!({});
    for (name, row) in object(pins)? {
        let bytes = files.get(name).ok_or_else(|| format!("missing {name}"))?;
        let digest = sha(bytes);
        if row[1] != digest {
            return Err(format!("changed source {name}").into());
        }
        items[name] = json!({"path":row[0],"bytes":bytes.len(),"sha256":digest});
    }
    Ok(items)
}
fn textures(resource: &Value) -> Result<Value> {
    let base = root().join("assets/fleet/sh001");
    let manifest = read(
        &base.join("TEXTURE-SOURCE.json"),
        "96c4c9699b81f50be5a8aefeeca74a6e4870e0bb981d1cd33a9ff2921cd2bd3c",
    )?;
    let mut values = json!({});
    for texture in array(&resource["design"]["textures"])? {
        let row = array(&manifest["assets"])?
            .iter()
            .find(|r| r["id"] == texture["asset"])
            .ok_or("missing shared texture")?;
        let name = string(&row["rgbaFile"])?;
        let size = index(&row["width"])? * index(&row["height"])? * 4;
        let blob = fs::read(base.join(name))?;
        if size != blob.len() || row["rgbaSHA256"] != sha(&blob) {
            return Err("changed shared texture".into());
        }
        values[format!("assets/fleet/sh001/{name}")] = json!({"bytes":size,"sha256":row["rgbaSHA256"],"source":format!("Sources/L337Core/Resources/OriginalShipTextures/{name}"),"license":row["license"]});
    }
    Ok(values)
}
fn unique<'a>(rows: &'a Value, id: &str) -> Result<&'a Value> {
    let mut records = array(rows)?.iter().filter(|r| r["id"] == id);
    let row = records.next().ok_or("missing source record")?;
    if records.next().is_some() {
        return Err("duplicate source record".into());
    }
    Ok(row)
}
fn authenticate(
    id: &str,
    p: &Value,
    files: &Outputs,
    ratio: &str,
) -> Result<(Value, Value, Value)> {
    let resource = model(&files["resource.toml"])?;
    let contract = model(&files["contract.toml"])?;
    let export = parse(&files["native-source.json"])?;
    let physical = parse(&files["physical.json"])?;
    let owner = parse(&files["ownership.json"])?;
    let database = parse(&files["native-export-manifest.json"])?;
    let path = format!("replacement-hulls/{id}-design.toml");
    if [&resource, &contract, &physical, &export, &owner]
        .iter()
        .any(|r| r["id"] != id)
        || resource["name"] != p["name"]
        || contract["name"] != p["name"]
        || contract["source"]["geometryFile"] != path
        || export["sourcePath"] != path
        || [
            &contract["source"]["geometrySHA256"],
            &export["sourceSHA256"],
            &physical["detailedSourceSHA256"],
            &owner["geometrySHA256"],
        ]
        .iter()
        .any(|&v| *v != p["geometry"])
        || physical["contractSHA256"] != p["pins"]["contract.toml"][1]
        || owner["contractSHA256"] != physical["contractSHA256"]
        || physical["componentSourceSHA256"] != p["pins"]["ownership.json"][1]
        || physical["dryMassKilograms"] != p["mass"]
        || physical["metresPerSourceUnitExact"] != ratio
        || physical["sourceOriginUnchanged"] != true
        || resource["nativeDesign"] != export["nativeDesign"]
        || contract["geometry"]["nativeFaceLimit"] != 512
        || num(&contract["performance"]["maxSpeed"])? != num(&p["speed"])?
    {
        return Err(format!("changed {id} creator binding").into());
    }
    let native = &files["native-source.json"];
    if unique(&database["models"], id)?
        != &json!({"id":id,"file":format!("{id}.json"),"sourcePath":path,"sourceSHA256":p["geometry"],"bytes":native.len(),"sha256":sha(native)})
    {
        return Err("unbound native export".into());
    }
    candidate::validate(id, p, files)?;
    Ok((resource, owner, physical))
}

fn build(key: &str, p: &Value, files: &Outputs) -> Result<Outputs> {
    let id = key.to_uppercase();
    let pins = provenance(files, &p["pins"])?;
    let a = i64::try_from(index(&p["scale"][0])?)?;
    let b = i64::try_from(index(&p["scale"][1])?)?;
    let ratio = Rational::new(a.into(), b.into()).to_string();
    let (resource, owner, engineering) = authenticate(&id, p, files, &ratio)?;
    let mut names: Vec<String> = if let Some(order) = p.get("order") {
        serde_json::from_value(order.clone())?
    } else {
        vec![]
    };
    let mut components = json!({});
    let mut memberships = vec![];
    let mut levels = vec![];
    let mut meshes = vec![];
    for (k, (field, variant)) in [("design", "detailed"), ("nativeDesign", "nativeCandidate")]
        .into_iter()
        .enumerate()
    {
        let mut mesh = Mesh::new(&resource[field], 1.)?;
        let parts = array(&owner["models"][field]["parts"])?;
        let (records, slots) = partition::stage(&mesh, parts, p, k, &mut names)?;
        memberships.extend(slots);
        components[variant] = records;
        exact(&mut mesh, a, b)?;
        let bounds = [f64::min, f64::max].map(|op| {
            [0, 1, 2].map(|i| {
                mesh.points
                    .iter()
                    .map(|v| v[i])
                    .reduce(op)
                    .unwrap_or(f64::NAN)
            })
        });
        if k == 0 && (bounds[1][2] - bounds[0][2] - num(&p["length"])?).abs() >= 1e-12 {
            return Err("changed source length".into());
        }
        levels.push(json!({"vertices":mesh.points.len(),"faces":mesh.triangles.len(),"components":parts.len(),"boundsMetres":bounds}));
        meshes.push(mesh);
    }
    if names.len() != index(&p["pieces"])? {
        return Err("changed local support count".into());
    }
    levels[1]["exactFaceLimit"] = json!(512);
    let (points, triangles) = geometry(&[&meshes[0], &meshes[1]], string(&p["magic"])?)?;
    let output = vec![
        ("source.vertices".to_owned(), points),
        ("source-triangles.bin".into(), triangles),
        ("source-piece-membership.bin".into(), memberships),
        (
            "COMPONENT-PIECES.json".into(),
            document(
                json!({"pieces":names,"detailed":components["detailed"],"nativeCandidate":components["nativeCandidate"]}),
            )?,
        ),
        (
            "visual.bin".into(),
            meshes[0].visual(string(&p["visual"])?, false, false)?,
        ),
    ];
    let scope = if key == "sh010" {
        "Convex local supports enclose both source meshes. Service wells are bridged locally; the central forebody channel is tested separately. Native qualification and ordinary placement pending."
    } else {
        "Source-local rounded convex supports; corresponding authored structural parts share a support while separate original well mouths keep separate local supports. Native and ordinary admission pending."
    };
    let mut manifest = json!({"id":id,"legacyRevision":p["revision"],"originalDesignSHA256":p["geometry"],"metresPerSourceUnit":ratio,"axes":"+Z forward, +Y up; original origin",
      "detailed":levels[0],"nativeCandidate":levels[1],"physicalAuthority":{"status":engineering["status"],"dryMassKg":engineering["dryMassKilograms"],"sha256":p["pins"]["physical.json"][1]},
      "collision":{"pieces":names.len(),"roundingMetres":0.02,"scope":scope},"legacyInputs":pins,"encoded":prepare::pins(&output),"sharedTextures":textures(&resource)?});
    candidate::append(key, &mut manifest, files);
    let mut outputs: Outputs = output.into_iter().collect();
    outputs.insert("MANIFEST.json".into(), document(manifest)?);
    Ok(outputs)
}
fn pinned_blobs(repo: &Path, revision: &str, pins: &Value) -> Result<Outputs> {
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected immutable revision".into());
    }
    let repo = repo.canonicalize()?;
    let git = || {
        let mut cmd = Command::new("git");
        cmd.current_dir(&repo)
            .args(["--no-replace-objects"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE");
        cmd
    };
    let top = git().args(["rev-parse", "--show-toplevel"]).output()?;
    if !top.status.success()
        || Path::new(std::str::from_utf8(&top.stdout)?.trim_end()).canonicalize()? != repo
    {
        return Err("expected repository root".into());
    }
    let mut out = Outputs::new();
    for (file, row) in object(pins)? {
        let spec = format!("{revision}:{}", string(&row[0])?);
        let result = git().args(["cat-file", "blob", "--", &spec]).output()?;
        if !result.status.success() || row[1] != sha(&result.stdout) {
            return Err(format!("missing or changed {spec}").into());
        }
        out.insert(file.clone(), result.stdout);
    }
    Ok(out)
}
fn inputs(key: &str, p: &Value, source: Option<&Path>) -> Result<Outputs> {
    let base = root().join("assets/fleet").join(key);
    let mut files = Outputs::new();
    let rev = string(&p["revision"])?;
    if let Some(repo) = source {
        files = pinned_blobs(repo, rev, &p["pins"])?;
    } else {
        for name in object(&p["pins"])?.keys() {
            let data = if name.ends_with(".py") {
                crate::geometry_history::historical_asset(&format!("assets/fleet/{key}/{name}"))?
            } else {
                fs::read(base.join(name))?
            };
            files.insert(name.clone(), data);
        }
    }
    if key == "sh022" {
        let data = if let Some(repo) = source {
            candidate::receipt(p, &pinned_blobs(repo, rev, &p["candidate"])?)?
        } else {
            fs::read(base.join(candidate::FILE))?
        };
        files.insert(candidate::FILE.into(), data);
    }
    Ok(files)
}
fn verify(base: &Path, p: &Value, outputs: &Outputs) -> Result<()> {
    for (name, data) in outputs {
        let committed = fs::read(base.join(name))?;
        if &committed != data {
            let pos = data
                .iter()
                .zip(&committed)
                .position(|(x, y)| x != y)
                .unwrap_or(data.len().min(committed.len()));
            return Err(format!("changed {name} at byte {pos}").into());
        }
    }
    if p["manifest"] != sha(&outputs["MANIFEST.json"]) {
        return Err("manifest digest differs".into());
    }
    Ok(())
}
pub fn run(args: &[String]) -> Result<()> {
    let (key, source) = match args {
        [key, flag] if flag == "--check" => (key, None),
        [key, flag, repo] if flag == "--legacy-repo" => (key, Some(Path::new(repo))),
        _ => return Err("expected creator shNNN --check | --legacy-repo PATH".into()),
    };
    let policies = policies()?;
    let p = policies.get(key).ok_or("unknown creator pack")?;
    let base = root().join("assets/fleet").join(key);
    let files = inputs(key, p, source)?;
    let outputs = build(key, p, &files)?;
    if source.is_none() {
        return verify(&base, p, &outputs);
    }
    if p["manifest"] != sha(&outputs["MANIFEST.json"]) {
        return Err("unrecognised rebuilt manifest".into());
    }
    fs::create_dir_all(&base)?;
    let all = files
        .iter()
        .chain(outputs.iter())
        .filter(|(name, _)| !name.ends_with(".py"));
    for (name, _) in all.clone() {
        prepare::validate_path(&base.join(name))?
    }
    for (name, data) in all {
        prepare::replace(&base.join(name), data)?
    }
    verify(&base, p, &outputs)
}

#[cfg(test)]
mod tests;
