//! Recreate the original exact facet stream directly from authenticated data.
//! The historical recipes are verified as bytes and are never executed.
use super::*;
use halfplane::Q;
use std::fmt::Write as _;
fn encode(model: &Value, ids: &[[usize; 2]]) -> Result<String> {
    let faces = array(&model["faces"])?;
    ensure(faces.len() == ids.len(), "ownership mismatch")?;
    let mut result = format!("meridian-exact-facets-v1 {}\n", ids.len());
    for (i, [part, local]) in ids.iter().enumerate() {
        let mut texture = model["faceTextures"][i].clone();
        let uv = texture
            .as_object_mut()
            .ok_or("texture")?
            .shift_remove("uv")
            .ok_or("uv")?;
        let mut style = json!({"material":model["faceMaterials"][i],"texture":texture});
        style.sort_all_objects();
        write!(result, "{part} {local} ")?;
        for b in serde_json::to_vec(&style)? {
            write!(result, "{b:02x}")?;
        }
        let face = array(&faces[i])?;
        ensure(face.len() == 3 && array(&uv)?.len() == 3, "corner count")?;
        for (k, p) in face.iter().enumerate() {
            let xyz = array(&model["vertices"][index(p)?])?;
            let tex = array(&uv[k])?;
            ensure(xyz.len() == 3 && tex.len() == 2, "corner fields")?;
            for v in xyz.iter().chain(tex) {
                let s = v.as_f64().ok_or("coordinate")?.to_string();
                let exp = s.split_once('.').map_or(0, |(_, d)| d.len());
                let q = Q::new(
                    s.replace('.', "").parse()?,
                    num_bigint::BigInt::from(10).pow(exp.try_into()?),
                );
                write!(result, " {}/{}", q.numer(), q.denom())?;
            }
        }
        result.push('\n');
    }
    Ok(result)
}
pub(super) fn export(project: &Path, binding: &Path, raw: &Path, out: &Path) -> Result<()> {
    let pins = original()?;
    let m = load(binding)?;
    ensure(
        hash(binding)? == pins[0]["sourceBindingSHA256"]
            && m["sourceCommit"] == pins[0]["sourceRevision"],
        "unsealed inputs",
    )?;
    let mut outputs = vec![];
    for (id, row) in IDS.into_iter().zip(array(&pins)?) {
        let name = format!("docs/fleet-physical/{id}-surface-union-blueprint.json");
        let p = checked(raw, &name)?;
        ensure(
            hash(&p)? == row["blueprintSHA256"] && m["files"][&name] == row["blueprintSHA256"],
            "blueprint",
        )?;
        let plan = load(&p)?;
        let recipe = string(&plan["recipe"]["path"])?;
        ensure(
            hash(&checked(raw, recipe)?)? == row["recipeSHA256"]
                && m["files"][recipe] == row["recipeSHA256"]
                && plan["inputs"] == row["allEightInputPins"],
            "recipe",
        )?;
        let mut inputs = BTreeMap::new();
        for (k, v) in row["allEightInputPins"].as_object().ok_or("pins")? {
            let b = fs::read(checked(raw, string(&v["path"])?)?)?;
            ensure(
                v["bytes"] == b.len() && v["sha256"] == sha(&b),
                "changed input",
            )?;
            inputs.insert(k.as_str(), b);
        }
        let ownership: Value = serde_json::from_slice(&inputs["ownership_bytes"])?;
        let parts = array(&ownership["models"]["nativeDesign"]["parts"])?;
        ensure(parts.len() == index(&row["components"])?, "parts")?;
        let mut ids = vec![];
        for part in parts {
            ensure(
                index(&part["faceStart"])? == ids.len(),
                "non-contiguous source",
            )?;
            let n = index(&part["index"])?;
            for k in 0..index(&part["faceCount"])? {
                ids.push([n, k])
            }
        }
        let data = replay(id, row, &inputs["resource_bytes"], Some(&ids))?;
        ensure(
            sha(data.as_bytes()) == row["exportSHA256"]
                && data.as_bytes()
                    == fs::read(project.join(format!("{BASE}/fixtures/{id}.facets")))?,
            "original bytes",
        )?;
        outputs.push((id, data));
    }
    fs::create_dir(out)?;
    for (id, data) in outputs {
        File::create_new(out.join(format!("{id}.facets")))?.write_all(data.as_bytes())?
    }
    save(&out.join("ORIGINAL-BINDINGS.json"), &pins)
}
// The sealed historical design contains rational UV corrections which the
// rounded display resource cannot express. Retain just those field deltas,
// old values and component lengths. Never patch a point, face or index.
fn replay(
    id: &str,
    row: &Value,
    resource: &[u8],
    ownership: Option<&[[usize; 2]]>,
) -> Result<String> {
    let authority: Value = serde_json::from_str(include_str!("field-authority.json"))?;
    let counts = array(&authority[id]["counts"])?;
    ensure(counts.len() == index(&row["components"])?, "owner count")?;
    let mut ids = vec![];
    for (part, count) in counts.iter().enumerate() {
        for local in 0..index(count)? {
            ids.push([part, local])
        }
    }
    ensure(
        ownership.is_none_or(|o| o == ids) && ids.len() == index(&row["sourceTriangles"])?,
        "original ownership",
    )?;
    let pin = &row["allEightInputPins"]["resource_bytes"];
    ensure(
        pin["sha256"] == sha(resource) && pin["bytes"] == resource.len(),
        "resource bytes",
    )?;
    let source: Value = toml::from_str(std::str::from_utf8(resource)?)?;
    let raw = encode(&source["nativeDesign"], &ids)?;
    let mut rows = raw
        .lines()
        .map(|s| s.split(' ').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    for change in array(&authority[id]["overrides"])? {
        let field = index(&change[1])?;
        ensure(
            matches!(field, 2 | 6 | 7 | 11 | 12 | 16 | 17),
            "forbidden field",
        )?;
        let slot = rows
            .get_mut(index(&change[0])?.checked_add(1).ok_or("index")?)
            .and_then(|r| r.get_mut(field))
            .ok_or("correction index")?;
        ensure(*slot == string(&change[2])?, "changed source field")?;
        *slot = string(&change[3])?;
    }
    let mut data = String::new();
    for row in rows {
        writeln!(data, "{}", row.join(" "))?
    }
    ensure(
        sha(data.as_bytes()) == row["exportSHA256"],
        "wrong exact export",
    )?;
    Ok(data)
}
#[test]
fn verify_resource_replay() -> Result<()> {
    for (id, row) in IDS.into_iter().zip(array(&original()?)?) {
        let root = crate::root();
        let expected = fs::read_to_string(root.join(format!("{BASE}/fixtures/{id}.facets")))?;
        let mut b =
            fs::read(root.join(format!("assets/fleet/{}/resource.toml", id.to_lowercase())))?;
        assert_eq!(replay(id, row, &b, None)?, expected);
        b[0] ^= 1;
        assert!(replay(id, row, &b, None).is_err());
    }
    Ok(())
}
