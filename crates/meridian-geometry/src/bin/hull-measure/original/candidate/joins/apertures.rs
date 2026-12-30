//! Verify each opening separately on the detailed, archived and reduced bodies.
use super::*;

fn sectors(
    m: &Model,
    major: usize,
    minor: usize,
    shield: bool,
) -> Result<Vec<(String, Vec<usize>)>> {
    let p = &m.parts[0];
    if p.vertex_start != 0 || p.vertex_count != major * minor || p.face_start != 0 {
        return Err("invalid ring".into());
    }
    let faces = &m.faces[..p.face_count];
    closed(faces, p.vertex_count, if shield { 0 } else { 2 })?;
    let mut ends = [0usize; 2];
    for &[a, b, c] in faces {
        let first = a.min(b).min(c) / minor;
        let last = a.max(b).max(c) / minor;
        if last == first + 1 || shield && last - first == major - 1 {
            continue;
        }
        if !shield && first == last && (first == 0 || first == major - 1) {
            ends[usize::from(first != 0)] += 1
        } else {
            return Err("face crosses sectors".into());
        }
    }
    if !shield && ends != [minor - 2; 2] {
        return Err("incomplete arc caps".into());
    }
    let mut groups = Vec::new();
    for i in 0..major - usize::from(!shield) {
        groups.push((
            String::new(),
            (i * minor..(i + 2) * minor)
                .map(|v| v % p.vertex_count)
                .collect(),
        ))
    }
    for p in &m.parts[1..] {
        groups.push((
            p.name.clone(),
            (p.vertex_start..p.vertex_start + p.vertex_count).collect(),
        ))
    }
    Ok(groups)
}

pub(super) fn audit(dir: &Path, h: &Hull, id: &str) -> Result<Details> {
    let data: Value =
        serde_json::from_slice(&fs::read(dir.join("CANDIDATE-CONTACTS-AND-APERTURE.json"))?)?;
    let mut probes = vec![];
    let (width, bow) = match id {
        "sh086" => (10., None),
        "sh088" => (12., Some(29.5)),
        "sh089" => (9.5, Some(18.3)),
        _ => return Err("unknown aperture".into()),
    };
    let shield = bow.is_none();
    if let Some(z) = bow {
        probes.push(("bow-gap".to_owned(), 0., z))
    }
    for (side, x) in [("port", -width), ("starboard", width)] {
        for z in [-4, 0, 4] {
            probes.push((format!("{side}-aperture-{z:+}"), x, f64::from(z)))
        }
    }
    let mut results = vec![];
    for (i, name) in ["detailed", "archivedNative", "candidateNative"]
        .iter()
        .enumerate()
    {
        let m = &h.meshes[i];
        let major = if shield { [48, 24, 16] } else { [45, 23, 13] };
        let groups = sectors(m, major[i], [12, 8, 4][i], shield)?;
        let mut row = vec![];
        for (route, x, z) in &probes {
            let mut proof = data["aperture"][name][route].clone();
            proof["name"] = serde_json::json!(route);
            proof["triangle"] =
                serde_json::json!([[x - 0.035, -5., z], [x + 0.035, -5., z], [x, -5., z + 0.07]]);
            proof["travel"] = serde_json::json!([0., -14., 0.]);
            let r: Route = serde_json::from_value(proof)?;
            let (points, scale) = inputs::dyadic(
                m.vertices
                    .iter()
                    .copied()
                    .chain(r.triangle)
                    .chain([r.travel])
                    .collect(),
                1.,
                0,
            )?;
            row.push((route.clone(), distance(&groups, &points, &scale, &r)?))
        }
        results.push(Pieces(row));
    }
    let levels: [Pieces<i64>; 3] = results.try_into().map_err(|_| "missing reference")?;
    let independent_aperture_millimetres = levels.into();
    Ok(if shield {
        Details::Shield {
            closed_loop_euler_characteristic: [0; 3].into(),
            independent_aperture_millimetres,
        }
    } else {
        Details::Split {
            open_arc_euler_characteristic: [2; 3].into(),
            independent_aperture_millimetres,
        }
    })
}
