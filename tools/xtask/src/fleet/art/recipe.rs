//! Project recipes retain all native longitudinal stations and their extrema.
use super::*;
use prepare::rebuild::Section;
pub(super) fn projected(points: &[Point], face: Face, texture: &Value) -> Result<Value> {
    let [a, b, c] = face.map(|i| points[i]);
    let normal = cross(sub(b, a), sub(c, a)).map(f64::abs);
    let mut axis = 0;
    for i in 1..3 {
        if normal[i] > normal[axis] {
            axis = i
        }
    }
    if normal[axis] == 0. {
        return Err("degenerate texture face".into());
    }
    let mut uv = vec![];
    for i in face {
        let [u, v] = [[2, 1], [0, 2], [0, 1]][axis];
        let round = |j: usize| format!("{:.6}", points[i][j] * 0.85).parse::<f64>();
        uv.push([round(u)?, round(v)?]);
    }
    Ok(json!({"texture":texture,"uv":uv}))
}
fn loft(s: Section) -> Result<Section> {
    let vertices = s.vertices.iter().step_by(3).cloned().collect::<Vec<_>>();
    let original = s.points()?;
    let rings = original.len() / 12;
    if !original.len().is_multiple_of(12) || !matches!(rings, 2 | 5) {
        return Err("wrong loft stations".into());
    }
    let mut last = f64::NEG_INFINITY;
    for ring in original.as_chunks::<12>().0 {
        if ring[0][2] <= last || ring.iter().any(|p| p[2] != ring[0][2]) {
            return Err("wrong axial progression".into());
        }
        last = ring[0][2];
        for axis in 0..3 {
            for op in [f64::max, f64::min] {
                let values = ring.iter().map(|p| p[axis]);
                if values.clone().reduce(op) != values.step_by(3).reduce(op) {
                    return Err("lost extremum".into());
                }
            }
        }
    }
    let material = s.materials.first().ok_or("missing material")?;
    let texture = &s.maps.first().ok_or("missing map")?["texture"];
    if s.materials.iter().any(|m| m != material) || s.maps.iter().any(|m| m["texture"] != *texture)
    {
        return Err("varied station palette".into());
    }
    let mut faces = vec![[3, 2, 1], [3, 1, 0]];
    for r in 0..rings - 1 {
        for i in 0..4 {
            let a = r * 4 + i;
            let b = r * 4 + (i + 1) % 4;
            faces.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
        }
    }
    let lo = 4 * (rings - 1);
    faces.extend([[lo, lo + 1, lo + 2], [lo, lo + 2, lo + 3]]);
    let pts = original.into_iter().step_by(3).collect::<Vec<_>>();
    let maps = faces
        .iter()
        .map(|&f| projected(&pts, f, texture))
        .collect::<Result<Vec<_>>>()?;
    Ok(Section {
        vertices,
        materials: vec![material.clone(); faces.len()],
        maps,
        faces,
    })
}
pub(super) fn create(key: &str, source: &Value, owners: &Value, digest: &Value) -> Result<Vec<u8>> {
    let (keep, expected): (&[usize], _) = match key {
        "sh060" => (&[1, 2, 3, 4, 13, 14, 17, 20], (28, 4)),
        "sh061" => (&[1, 2, 8, 9, 13, 16], (22, 6)),
        "sh052" => (&[1, 2, 3, 4, 9, 13, 19, 23], (23, 12)),
        "sh053" => (&[1, 2, 9, 13, 19, 23], (25, 14)),
        _ => return Err("no project reduction".into()),
    };
    let raw = &source["nativeDesign"];
    let mut model = json!({});
    for field in [
        "materials",
        "license",
        "appearanceLicense",
        "appearanceSource",
        "paletteName",
        "textures",
    ] {
        model[field] = raw[field].clone()
    }
    model["source"] = json!(format!(
        "Project-authored {} native artwork candidate from the frozen original mesh",
        string(&source["name"])?
    ));
    for field in ["vertices", "faces", "faceMaterials", "faceTextures"] {
        model[field] = json!([])
    }
    let mut counts = BTreeMap::new();
    let mut parts = vec![];
    let mut omitted = vec![];
    for (i, p) in array(&owners["models"]["nativeDesign"]["parts"])?
        .iter()
        .enumerate()
    {
        let name = string(&p["name"])?;
        let count = counts.entry(name).or_insert(0usize);
        *count += 1;
        if p["creatorMethod"] == "Mesh.well" && !keep.contains(&i) {
            omitted.push(i);
            continue;
        }
        let mut section = Section::extract(raw, p)?;
        let mut mode = "original";
        if p["creatorMethod"] == "Hull.loft / Hull.solid" {
            section = loft(section)?;
            mode = "resampled original longitudinal stations";
        }
        let torus = p["creatorMethod"] == "Mesh.torus / Mesh.raw";
        if torus {
            section = collar::reduce(&section)?;
            mode = "resampled original toroidal rings";
        }
        Section::solid(
            &section.points()?,
            &section.faces,
            if torus { 0 } else { 2 },
        )?;
        let row = section.append(&mut model, p, false)?;
        parts.push(json!({"name":name,"originalPartIndex":i,"originalOccurrence":*count,"mode":mode,
            "vertexStart":row["vertexStart"],"vertexCount":row["vertexCount"],"faceStart":row["faceStart"],"faceCount":row["faceCount"]}));
    }
    if expected != (parts.len(), omitted.len())
        || !(1..=512).contains(&array(&model["faces"])?.len())
    {
        return Err("changed recipe inventory or budget".into());
    }
    encode_line(
        &json!({"id":key.to_uppercase(),"status":"PROJECT_AUTHORED_ARTWORK_CANDIDATE","originalSourceSHA256":digest,"archivedNativeFaces":array(&raw["faces"])?.len(),"nativeFaceLimit":512,
        "omittedBlindWellParts":omitted,"parts":parts,"nativeCandidate":model}),
    )
}
