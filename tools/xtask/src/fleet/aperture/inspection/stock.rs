//! Compare original Vulture artwork to immutable L337 blobs and independent Meridian groups.
use super::*;
use crate::local::Repository;
#[cfg(test)]
mod tests;
const REVISION: &str = "d03f1b4ecfd7588bb6b27763e31c230ebe1fbf5a";
fn contracts() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("stock/contracts.json"))?)
}
fn groups(db: &Repository, id: &str, pin: &Value) -> Result<Value> {
    let path = string(&pin["path"])?;
    let raw = db
        .blob(string(&pin["meridianRevision"])?, path)
        .or_else(|_| db.blob("HEAD", path))?;
    if sha(&raw) != pin["sha256"] {
        return Err("changed group archive hash".into());
    }
    let archive: Value = serde_json::from_slice(&raw)?;
    if archive["id"] != id {
        return Err("wrong group identity".into());
    }
    Ok(archive)
}
fn selection(base: &Path, selected: &Path) -> Result<(String, Value, Value)> {
    for (id, spec) in contracts()?.as_object().ok_or("registry")? {
        let path = base.join(string(&spec["path"])?);
        if selected == path || base.join(selected) == path {
            prepare::validate_path(&path)?;
            return Ok((
                id.clone(),
                spec.clone(),
                serde_json::from_slice(&fs::read(path)?)?,
            ));
        }
    }
    Err("choose a bundled stock inspection package".into())
}
fn originals(db: &Repository, revision: &str, spec: &Value, p: &Value) -> Result<Value> {
    let mut result = json!({});
    for (name, v) in spec["files"].as_object().ok_or("missing source paths")? {
        let raw = db.blob(revision, string(v)?)?;
        if p["sourceFiles"][name] != json!({"path":v,"sha256":sha(&raw)}) {
            return Err(format!("source mismatch for {v}").into());
        }
        result[name] = match name.as_str() {
            "resource" | "contract" => model(&raw)?,
            "license" => json!(String::from_utf8(raw)?),
            _ => serde_json::from_slice(&raw)?,
        };
    }
    Ok(result)
}
fn verify(
    id: &str,
    spec: &Value,
    doc: &Value,
    revision: &str,
    meridian: &Repository,
    legacy: &Path,
) -> Result<()> {
    let p = &doc["provenance"];
    if doc["id"] != id || p["legacyRevision"] != revision || p["groupSource"] != spec["pin"] {
        return Err("changed original identity, revision or group provenance".into());
    }
    let archive = groups(meridian, id, &spec["pin"])?;
    for level in ["detail", "native"] {
        let ids = &doc[level]["groups"];
        if array(ids)?.iter().any(|x| !x.is_i64()) || *ids != archive[level]["groups"] {
            return Err(format!("changed {level} group membership").into());
        }
    }
    let data = originals(&Repository::open(legacy)?, revision, spec, p)?;
    validate(id, doc, &data)
}
fn validate(id: &str, doc: &Value, data: &Value) -> Result<()> {
    let p = &doc["provenance"];
    let resource = &data["resource"];
    let contract = &data["contract"];
    let physical = &data["engineering"];
    let native = &data["native"];
    if ["resource", "contract", "native", "engineering", "ownership"]
        .iter()
        .any(|&key| data[key]["id"] != id)
        || resource["name"] != doc["name"]
        || contract["name"] != doc["name"]
    {
        return Err("source identity mismatch".into());
    }
    if [
        &native["sourceSHA256"],
        &physical["detailedSourceSHA256"],
        &data["ownership"]["geometrySHA256"],
        &contract["source"]["geometrySHA256"],
    ]
    .iter()
    .any(|&v| v != &p["geometrySHA256"])
        || data["license"] != p["license"]
        || resource["nativeDesign"] != native["nativeDesign"]
    {
        return Err("geometry, licence or native archive mismatch".into());
    }
    if doc.get("engineering") != Some(&Value::Null)
        || doc["flight"].get("maxSpeed") != Some(&Value::Null)
        || doc["clearances"] != json!([])
        || doc["schema"] != 2
        || num(&doc["metresPerUnit"])? != units(&physical["metresPerSourceUnitExact"])?
    {
        return Err("expected original inspection scale and scope".into());
    }
    for (lod, model, field) in [
        ("detail", "design", "faceMaterials"),
        ("native", "nativeDesign", "nativeFaceMaterials"),
    ] {
        let mut s = resource[model].clone();
        if doc[lod]["vertices"] != s["vertices"]
            || doc[lod]["triangles"] != s["faces"]
            || doc[field] != s["faceMaterials"]
        {
            return Err(format!("changed {lod} geometry or materials").into());
        }
        if s["license"] != "MIT"
            || s["appearanceLicense"] != "MIT"
            || ["textures", "faceTextures"]
                .iter()
                .any(|&key| s.get(key).is_some_and(|v| *v != json!([])))
        {
            return Err(format!("unexpected {lod} appearance").into());
        }
        s["faceTextures"] = json!([]);
        if doc["materials"] != Value::Array(prepare::appearance(&s)?.0) {
            return Err(format!("changed {lod} palette").into());
        }
    }
    Ok(())
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    let [selected, legacy] = args else {
        return Err("verify-stock PACKAGE L337_REPOSITORY".into());
    };
    let base = root().canonicalize()?;
    let (id, spec, doc) = selection(&base, Path::new(selected))?;
    verify(
        &id,
        &spec,
        &doc,
        REVISION,
        &Repository::open(&base)?,
        Path::new(legacy),
    )?;
    println!(
        "{id} matches all six original inputs, both meshes, both material streams and both Meridian group arrays."
    );
    Ok(())
}
