//! The two closed Saiga collars need overlapping supports at each sector boundary.
use super::*;
use prepare::rebuild::Section;
pub(super) const NAME: &str = "radial structural collar";
pub(super) fn engineering(files: &Outputs) -> Result<Value> {
    let bytes = &files["engineering.json"];
    let e = parse(bytes)?;
    if bytes != &files["decimal80-record.json"]
        || e["id"] != "SH061"
        || e["metresPerSourceUnitExact"] != "20"
        || e["dryMassKilograms"] != 284291
    {
        return Err("changed Saiga dry record".into());
    }
    Ok(
        json!({"metresPerSourceUnit":e["metresPerSourceUnit"],"emptyDryReference":{"massKg":e["dryMassKilograms"],"centreMetres":e["centreOfMassMetres"],"inertiaAboutCentreOfMassKgM2":e["inertiaAboutCentreOfMassKgM2"],"id":{"id":e["id"],"archive":"engineering.json","bytes":bytes.len(),"sha256":sha(bytes)}}}),
    )
}
pub(super) fn probes(pack: &Pack) -> Result<Vec<Value>> {
    let mut record = pack.file("candidate-sector-support.json")?;
    record["routes"]
        .as_array_mut()
        .ok_or("missing routes")?
        .retain(|row| {
            matches!(
                row["name"].as_str(),
                Some("port-outboard-upper" | "starboard-outboard-upper" | "ventral-outside-collar")
            )
        });
    prepare::probes(&record["routes"])
}
pub(super) fn reduce(s: &Section) -> Result<Section> {
    let original = s.points()?;
    if original.len() != 192 {
        return Err("changed collar stations".into());
    }
    let indices = (0..24)
        .step_by(3)
        .flat_map(|r| (0..8).step_by(2).map(move |j| r * 8 + j))
        .collect::<Vec<usize>>();
    for axis in 0..3 {
        for op in [f64::max, f64::min] {
            if original.iter().map(|v| v[axis]).reduce(op)
                != indices.iter().map(|&i| original[i][axis]).reduce(op)
            {
                return Err("lost collar extremum".into());
            }
        }
    }
    let material = s.materials.first().ok_or("missing collar material")?;
    let texture = &s.maps.first().ok_or("missing collar UV")?["texture"];
    if s.materials.iter().any(|m| m != material) || s.maps.iter().any(|m| m["texture"] != *texture)
    {
        return Err("changed collar palette".into());
    }
    let mut faces = vec![];
    for i in 0..32 {
        let b = (i + 4) % 32;
        let d = i / 4 * 4 + (i + 1) % 4;
        let c = (d + 4) % 32;
        faces.extend([[i, b, c], [i, c, d]]);
    }
    let points = indices.iter().map(|&i| original[i]).collect::<Vec<_>>();
    let maps = faces
        .iter()
        .map(|&f| recipe::projected(&points, f, texture))
        .collect::<Result<Vec<_>>>()?;
    Ok(Section {
        vertices: indices.iter().map(|&i| s.vertices[i].clone()).collect(),
        materials: vec![material.clone(); faces.len()],
        maps,
        faces,
    })
}
pub(super) fn sectors(
    pack: &Pack,
    reduced: bool,
    a: &Assembly,
    slots: &mut Vec<(String, usize)>,
    spans: &mut Vec<Vec<usize>>,
) -> Result<()> {
    if slots.len() != 56 {
        return Err("unexpected Saiga artwork".into());
    }
    for i in 0..16 {
        slots.push((format!("{NAME}[{}]-sector-{}", 1 + i / 8, 1 + i % 8), 1));
        spans.push(vec![])
    }
    let models = &pack.owners["models"];
    let low = if reduced {
        (&pack.candidate["parts"], a.split, 8, 4)
    } else {
        (&models["nativeDesign"]["parts"], a.split, 24, 8)
    };
    for (parts, offset, rings, width) in [(&models["design"]["parts"], 0, 48, 12), low] {
        let collars = array(parts)?
            .iter()
            .filter(|p| p["name"] == NAME)
            .collect::<Vec<_>>();
        if collars.len() != 2 {
            return Err("wrong collar count".into());
        }
        for (i, c) in collars.iter().enumerate() {
            if c["vertexCount"] != rings * width || c["faceCount"] != 2 * rings * width {
                return Err("changed collar sampling".into());
            }
            let base = offset + index(&c["vertexStart"])?;
            for j in 0..8 {
                let span = &mut spans[56 + i * 8 + j];
                for r in j * rings / 8..=(j + 1) * rings / 8 {
                    let start = base + (r % rings) * width;
                    span.extend(start..start + width);
                }
                span.sort_unstable();
            }
        }
    }
    Ok(())
}
