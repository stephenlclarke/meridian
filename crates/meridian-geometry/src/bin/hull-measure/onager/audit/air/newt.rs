//! Independent containment and clearance proofs for the closed cryostasis vessel.
use super::*;
use num_traits::{Signed, Zero};
use serde::Serialize;
use std::collections::BTreeSet;
const PACKAGE: &str = "4d21284273415002a1480b17e0e1c3f62b9df85d06f6a5ae1af38aa816551eb5";

fn read(name: &str, pin: &str) -> ResultOf<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../integration/sh040-newt-escape-pod")
        .join(name);
    let bytes = fs::read(path)?;
    check(&bytes, pin)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn source() -> ResultOf<Source> {
    let p = read("NEWT-STUDIO.json", PACKAGE)?;
    let factor = p["metresPerUnit"].as_f64().ok_or("scale")?;
    if factor != 60. / 19. || p["roundingMetres"] != RADIUS {
        return Err("changed capsule rounding or scale".into());
    }
    let mut cloud = vec![];
    let mut faces = vec![];
    for (domain, n, t) in [("detail", 256, 416), ("native", 48, 92)] {
        let v: Vec<V> = serde_json::from_value(p[domain]["vertices"].clone())?;
        let f: Vec<[usize; 3]> = serde_json::from_value(p[domain]["triangles"].clone())?;
        if v.len() != n
            || f.len() != t
            || f.iter().flatten().any(|&i| i >= n)
            || p[domain]["groups"] != json!(vec![0; n])
        {
            return Err("changed one-piece source".into());
        }
        let offset = cloud.len();
        faces.extend(f.into_iter().map(|face| face.map(|i| i + offset)));
        cloud.extend(v.into_iter().map(|v| v.map(|x| x * factor)));
    }
    if cloud[..48] != cloud[256..] || cloud.iter().flatten().any(|x| x.abs() >= 2.) {
        return Err("capsule exceeds split bound".into());
    }
    Ok(Source {
        revision: Value::Null,
        cloud,
        faces,
        groups: vec![(0..48).collect()],
        labels: vec!["capsule".into()],
    })
}

// Consider every non-collinear triple, including alternate coplanar diagonals.
// Use a positive common divisor to preserve the direction of the half-space.
fn planes(shell: &[Point], detail: &[Point]) -> ResultOf<usize> {
    let mut all = BTreeSet::new();
    for (i, a) in shell.iter().enumerate() {
        for (j, b) in shell.iter().enumerate().skip(i + 1) {
            let ab = mesh::sub(b, a);
            for c in &shell[j + 1..] {
                let mut n = mesh::cross(&ab, &mesh::sub(c, a));
                let Some(unit) = n.iter().find(|x| !x.is_zero()).map(|x| x.abs()) else {
                    continue;
                };
                let mut h = mesh::dot(&n, a);
                let mut sign = std::cmp::Ordering::Equal;
                for p in shell {
                    let cmp = mesh::dot(&n, p).cmp(&h);
                    if cmp.is_eq() {
                        continue;
                    }
                    if sign != cmp && !sign.is_eq() {
                        sign = std::cmp::Ordering::Equal;
                        break;
                    }
                    sign = cmp;
                }
                if sign.is_eq() {
                    continue;
                }
                if sign.is_gt() {
                    n = n.map(|x| -x);
                    h = -h
                }
                let key = (
                    n.each_ref().map(|x| Q::new(x.clone(), unit.clone())),
                    Q::new(h.clone(), unit),
                );
                if all.insert(key) && detail.iter().any(|v| mesh::dot(&n, v) > h) {
                    return Err("detail escapes Newt shell".into());
                }
            }
        }
    }
    if all.len() < 4 {
        return Err("degenerate capsule".into());
    }
    Ok(all.len())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Certificate {
    native_vertices: usize,
    detailed_vertices: usize,
    exact_support_planes: usize,
    support_fan_triangles: usize,
    shared_forward_vertex: usize,
    exposed_lower_millimetres: usize,
    complete_upper_millimetres: Value,
}
fn certify(s: &Source, domains: &[Vec<Face>; 2]) -> ResultOf<Certificate> {
    let indices: Fan = serde_json::from_value(read(
        "SUPPORT-FAN.json",
        "ceef2a633361b262ad7feff2c6a4658244ebb4b928aa620ac4e614a347d61e6b",
    )?)?;
    let shell = &s.cloud[256..];
    let points = shell.iter().copied().map(exact).collect::<Vec<_>>();
    let detail = s.cloud[..256]
        .iter()
        .copied()
        .map(exact)
        .collect::<Vec<_>>();
    let count = planes(&points, &detail)?;
    if indices.len() != 92 {
        return Err("unexpected Newt topology".into());
    }
    surface::certify(&points, scale(), &indices)?;
    let mut forward = 0;
    for (i, v) in shell.iter().enumerate() {
        if v[2] > shell[forward][2] {
            forward = i
        }
    }
    if s.cloud[forward] != shell[forward] || s.cloud.iter().any(|v| v[2] > shell[forward][2]) {
        return Err("missing shared forward vertex".into());
    }
    let patches = indices
        .iter()
        .map(|f| f.map(|i| shell[i]))
        .flat_map(split)
        .flat_map(split)
        .map(measure::grid)
        .collect::<Vec<_>>();
    let mut bounds = json!({});
    for (lod, faces) in ["detailed", "native"].into_iter().zip(domains) {
        let index = mesh::Index::new(faces.iter().copied().map(measure::grid).collect())?;
        let mm = surface::full_upper(&index, patches.clone(), 28)
            .to_i64()
            .ok_or("bound overflow")?
            + 1;
        if mm > 29 {
            return Err("Newt fit exceeds allowance".into());
        }
        bounds[lod] = json!(mm)
    }
    Ok(Certificate {
        native_vertices: points.len(),
        detailed_vertices: detail.len(),
        exact_support_planes: count,
        support_fan_triangles: indices.len(),
        shared_forward_vertex: forward,
        exposed_lower_millimetres: 20,
        complete_upper_millimetres: bounds,
    })
}
fn audit(s: &Source, domains: &[Vec<Face>; 2]) -> ResultOf<Value> {
    let data = include_bytes!("../../air/sh040.json");
    check(
        data,
        "d1a0d835eddab37e130aa72ebc8c7d3a3d080a74fe803b8bd99af757be06d565",
    )?;
    let parts = s.rebuild(data, 1)?;
    let shell = &parts[0];
    let detail = s.cloud[..256]
        .iter()
        .copied()
        .map(exact)
        .collect::<Vec<_>>();
    for &(face, _) in &shell.supports {
        let [a, b, c] = face.map(exact);
        let n = mesh::cross(&mesh::sub(&b, &a), &mesh::sub(&c, &a));
        let h = mesh::dot(&n, &a);
        if detail.iter().any(|v| mesh::dot(&n, v) > h) {
            return Err("Newt containment failed".into());
        }
    }
    let samples = samples::exposed(&parts, 0);
    let points = samples.iter().map(|s| s.point).collect::<Vec<_>>();
    let mut report = json!({});
    for (lod, faces) in ["detailed", "native"].into_iter().zip(domains) {
        let tree = measure::index(faces);
        let (i, face, q, d) = measure::farthest(&tree, faces, &points, [356, 81])?;
        let sample = &samples[i];
        let lower = (d * 1000.) as i64 - 1;
        sample.certify(
            &parts,
            0,
            &faces.iter().map(|t| t.map(exact)).collect::<Vec<_>>(),
            lower,
        )?;
        let ids = sample
            .face
            .iter()
            .map(|v| s.cloud.iter().position(|p| p == v).ok_or("missing vertex"))
            .collect::<Result<Vec<_>, _>>()?;
        let mm = upper::millimetres(&tree, faces, 25, &shell.fan);
        report[lod] = json!({"largestSample":{"metres":d,"beyondPaddingMetres":(d-RADIUS).max(0.),"point":points[i],"closestPoint":q,"face":face,"certifiedLowerMillimetres":lower,"supportFacetGlobalVertices":ids,"supportFacetWeightNumeratorsOver12":sample.weights},"fullUpperMillimetres":mm});
    }
    Ok(
        json!({"hull":"SH040","packageSHA256":PACKAGE,"containment":{"detailedVerticesChecked":detail.len(),"nativeUniqueVertices":shell.points.len(),"exactSupportPlanesChecked":shell.supports.len(),"allDetailedContained":true},"summary":report}),
    )
}
pub(super) fn run(mode: Option<&str>) -> ResultOf<()> {
    let s = source()?;
    let domains = [&s.faces[..416], &s.faces[416..]]
        .map(|rows| rows.iter().map(|t| t.map(|i| s.cloud[i])).collect());
    match mode {
        Some("--certified-fit") => {
            println!("{}", serde_json::to_string_pretty(&certify(&s, &domains)?)?)
        }
        None => println!("{}", serde_json::to_string_pretty(&audit(&s, &domains)?)?),
        _ => return Err("invalid Newt mode".into()),
    }
    Ok(())
}
