//! SH171 uses distinct collision and inspection meshes. No stock record grants equipment.
use super::*;
use std::io::Write;
mod finite;
mod inspection;
mod moments;
#[cfg(test)]
mod tests;

const MESH: &str = "432e703c435b25ad13a6430a647c8c0d7995935d23c0cc469d202af579db2261";
const TRIAL: &str = "21ae0457d3d18e4c21eff22b6db48cad88127c81416e72f3e873592f2a00dfc9";
const ASSET: &str = "assets/fleet/sh171";
const PROOF: &str = "integration/sh171-medusa";
fn require(ok: bool, what: &str) -> Result<()> {
    if !ok {
        return Err(format!("SH171 {what}").into());
    }
    Ok(())
}
fn closed(faces: &[[usize; 3]]) -> Result<usize> {
    let mut edges = BTreeSet::new();
    for &[a, b, c] in faces {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            require(x != y && edges.insert((x, y)), "invalid directed edge")?;
        }
    }
    require(
        edges.iter().all(|&(a, b)| edges.contains(&(b, a))),
        "open mesh",
    )?;
    Ok(edges.iter().map(|e| e.0).collect::<BTreeSet<_>>().len())
}
fn collision(bytes: &[u8]) -> Result<Vec<u8>> {
    require(sha(bytes) == MESH, "changed collision source")?;
    let v: Value = serde_json::from_slice(bytes)?;
    let data = json!({"vertices":v["candidate"]["verticesMetres"],"faces":v["candidate"]["faces"]});
    let m = Mesh::new(&data, 1.)?;
    require(
        m.points.len() == 372
            && m.triangles.len() == 512
            && v["populatedFaces"] == 512
            && closed(&m.triangles)? == 372,
        "collision budget or unused vertex",
    )?;
    let (mut bytes, indices) = geometry(&[&m], "MPHYS001")?;
    bytes.splice(12..12, 512u32.to_le_bytes());
    bytes.extend(indices);
    Ok(bytes)
}
fn supports(bytes: &[u8]) -> Result<Vec<u8>> {
    require(sha(bytes) == TRIAL, "changed support trial")?;
    require(
        &bytes[..8] == b"MDU512T1"
            && bytes[8..40]
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>()
                == MESH
            && bytes[40..44] == 70u32.to_le_bytes(),
        "invalid trial header",
    )?;
    let mut pos = 44;
    for _ in 0..70 {
        let count =
            u32::from_le_bytes(bytes.get(pos..pos + 4).ok_or("short trial")?.try_into()?) as usize;
        require((4..=8).contains(&count), "trial support size")?;
        pos += 4 + 24 * count;
    }
    require(bytes.len() == pos + 4 * (24 + 56), "trial suffix")?;
    Ok([b"MDU512S1".as_slice(), &bytes[40..pos]].concat())
}
fn flight(check: bool) -> Result<()> {
    let src = root().join(format!("{PROOF}-flight"));
    let path = root().join(ASSET);
    prepare::early::publish(
        &[
            (
                path.join("flight.physics"),
                collision(&fs::read(src.join("NATIVE-STRUCTURE-SPANS.json"))?)?,
            ),
            (
                path.join("flight.supports"),
                supports(&fs::read(src.join("adapter-trial.bin"))?)?,
            ),
        ],
        check,
    )
}
pub(crate) fn run(flags: &[String]) -> Result<()> {
    let check = flags.last().is_some_and(|v| v == "--check");
    match &flags[..flags.len() - usize::from(check)] {
        [cmd] if cmd == "--flight" => flight(check),
        [cmd] if cmd == "--stock" => finite::stock(check),
        [] => inspection::build(check),
        [cmd] if cmd == "--shield" && !check => std::io::stdout()
            .lock()
            .write_all(&inspection::shield()?)
            .map_err(Into::into),
        [cmd, path] if cmd == "--studio-definition" && !check => {
            inspection::studio(Path::new(path))
        }
        [cmd, path] if cmd == "--author-shield" && !check => inspection::author(Path::new(path)),
        [cmd, path] if cmd == "--stage-inputs" && !check => finite::stage(Path::new(path)),
        _ => Err("expected --stock or --flight [--check], or --stage-inputs DIR".into()),
    }
}

// The pinned resource stores one field per line. Parse its numeric arrays directly
// and verify the repeated blank map without building a TOML tree for 238,776 maps.
fn resource(bytes: &[u8]) -> Result<Value> {
    let text = std::str::from_utf8(bytes)?;
    let (header, rest) = text.split_once("\n[design]\n").ok_or("missing design")?;
    let (detail, rest) = rest
        .split_once("\n[nativeDesign]\n")
        .ok_or("missing native")?;
    let (native, _) = rest
        .split_once("\n[[profiles]]")
        .ok_or("missing profiles")?;
    let mut ship = model(header.as_bytes())?;
    for (key, body) in [("design", detail), ("nativeDesign", native)] {
        let mut attrs = String::new();
        let mut arrays = json!({});
        let mut maps = None;
        for line in body.lines().filter(|line| !line.is_empty()) {
            let (field, value) = line.split_once(" = ").ok_or("malformed source field")?;
            match field {
                "vertices" | "faces" | "faceMaterials" => {
                    arrays[field] = serde_json::from_str(value)?
                }
                "faceTextures" => maps = Some(value),
                _ => {
                    attrs.push_str(line);
                    attrs.push('\n');
                }
            }
        }
        let count = array(&arrays["faces"])?.len();
        let entry = "{ texture = -1, uv = [[0.0,0.0],[0.0,0.0],[0.0,0.0]] }";
        let expected = format!("[{}]", vec![entry; count].join(","));
        require(
            maps == Some(expected.as_str()),
            "changed blank texture assignments",
        )?;
        let mut mesh = model(attrs.as_bytes())?;
        mesh.as_object_mut()
            .ok_or("mesh attributes")?
            .append(arrays.as_object_mut().ok_or("mesh arrays")?);
        mesh["faceTextures"] = json!([]);
        ship[key] = mesh;
    }
    Ok(ship)
}
fn exported(raw: &[u8], native: &Value) -> Result<Value> {
    let mut export: Value = serde_json::from_slice(raw)?;
    let maps = export["nativeDesign"]["faceTextures"].take();
    let blank = json!({"texture":-1,"uv":[[0.,0.],[0.,0.],[0.,0.]]});
    require(
        array(&maps)?.len() == array(&native["faces"])?.len()
            && array(&maps)?.iter().all(|m| *m == blank),
        "native map",
    )?;
    export["nativeDesign"]["faceTextures"] = json!([]);
    require(export["nativeDesign"] == *native, "changed native artwork")?;
    Ok(export)
}
