//! The bow arc uses overlapping collision spans while Studio retains the
//! creator's original part names and single membership per vertex.
use super::*;
use prepare::rebuild::Section;
const ARC: &str = "open curved loop";
const PROBES: [&str; 4] = [
    "dorsal-exterior",
    "ventral-exterior",
    "port-outer-arc",
    "starboard-outer-arc",
];
pub(super) fn probes(pack: &Pack) -> Result<Vec<Value>> {
    let mut probes = prepare::probes(&pack.file("CANDIDATE-ROUTES.json")?["routes"])?;
    probes.retain(|r| r["name"].as_str().is_some_and(|n| PROBES.contains(&n)));
    Ok(probes)
}
pub(super) fn spans(pack: &Pack, a: &mut Assembly, reduced: bool) -> Result<Vec<u8>> {
    let collar = pack.key == "sh061";
    let special = if collar { collar::NAME } else { ARC };
    let mut membership = vec![[u8::MAX; 2]; a.points.len()];
    let mut spans = vec![];
    let mut slots = vec![];
    for (i, (part, n)) in a.slots.iter().enumerate() {
        if part != special {
            spans.push(a.members(i));
            slots.push((format!("{part}[{n}]"), 1));
        }
    }
    if collar {
        collar::sectors(pack, reduced, a, &mut slots, &mut spans)?;
    } else {
        if slots.len() != 23 {
            return Err("missing open arc".into());
        }
        for i in 1..=12 {
            slots.push((format!("{ARC}/span-{i:02}"), 1));
            spans.push(vec![]);
        }
    }
    let models = &pack.owners["models"];
    let low = if reduced {
        (
            &pack.candidate["nativeCandidate"],
            &pack.candidate["parts"],
            a.split,
            12usize,
            4,
        )
    } else {
        (
            &pack.resource["nativeDesign"],
            &models["nativeDesign"]["parts"],
            a.split,
            22,
            8,
        )
    };
    if !collar {
        for (_, parts, offset, steps, width) in [
            (
                &pack.resource["design"],
                &models["design"]["parts"],
                0,
                44,
                12,
            ),
            low,
        ] {
            let arc = array(parts)?
                .iter()
                .filter(|p| p["name"] == ARC)
                .collect::<Vec<_>>();
            let [arc] = arc.as_slice() else {
                return Err("missing or ambiguous arc".into());
            };
            if arc["vertexCount"] != (steps + 1) * width {
                return Err("changed arc sampling".into());
            }
            let base = offset + index(&arc["vertexStart"])?;
            for (n, span) in spans[23..].iter_mut().enumerate() {
                let first = n * steps / 12;
                let last = ((n + 1) * steps).div_ceil(12);
                span.extend(base + first * width..base + (last + 1) * width);
            }
        }
    }
    for (slot, ids) in spans.iter().enumerate() {
        for &v in ids {
            let pair = membership.get_mut(v).ok_or("bad span")?;
            *pair
                .iter_mut()
                .find(|p| **p == u8::MAX)
                .ok_or("overlapping three spans")? = u8::try_from(slot)?;
        }
    }
    if membership.iter().any(|p| p[0] == u8::MAX) {
        return Err("unassigned vertex".into());
    }
    for (model, _, offset, _, _) in [
        (
            &pack.resource["design"],
            &models["design"]["parts"],
            0,
            44,
            12,
        ),
        low,
    ] {
        for f in Mesh::new(model, pack.scale)?.triangles {
            if !membership[f[0] + offset].iter().any(|&slot| {
                slot != u8::MAX && f.iter().all(|&v| membership[v + offset].contains(&slot))
            }) {
                return Err("uncovered triangle".into());
            }
        }
    }
    a.slots = slots;
    a.spans = spans;
    Ok(membership.into_iter().flatten().collect())
}

pub(super) fn pieces(pack: &Pack, items: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    let mut a = pack.assembly(true)?;
    let membership = spans(pack, &mut a, true)?;
    let names = a.slots.iter().map(|(s, _)| s).collect::<Vec<_>>();
    items.insert(3, ("collision-piece-membership.bin".into(), membership));
    items[4].1 = encode_line(&json!({"pieces":names,"roundingMetres":0.02}))?;
    Ok(())
}
pub(super) fn package(mut items: Vec<(String, Vec<u8>)>, mut package: Value) -> Result<Outputs> {
    let provenance = &mut package["provenance"];
    let candidate = provenance["separateNativeCandidate"]
        .as_object_mut()
        .ok_or("no candidate")?;
    candidate.shift_insert(3, "recipeOrigin".into(), json!("frozen creator recipe"));
    let provenance = provenance.as_object_mut().ok_or("no provenance")?;
    let candidate = provenance
        .shift_remove("separateNativeCandidate")
        .ok_or("missing native")?;
    provenance.shift_insert(4, "generatedInspectionCandidate".into(), candidate);
    items.push(("RABBIT-EXPLORER-STUDIO.json".into(), encode_line(&package)?));
    let manifest = json!({"id":"SH066","originalScaleRatio":[30000000,2547773],"archivedDetailFaces":2648,"archivedNativeFaces":888,
        "candidateNativeFaces":480,"candidateNativeFaceLimit":512,"artworkGroups":24,"collisionGroups":35,"outputs":pins(&items)});
    items.push(("SOURCE-GEOMETRY.json".into(), encode_line(&manifest)?));
    Ok(items.into_iter().collect())
}

pub(super) fn gap(section: &Section, width: usize) -> Result<i64> {
    let pts = section.points()?;
    let end = pts.len().checked_sub(width).ok_or("missing cap")?;
    for start in [0, end] {
        if section
            .faces
            .iter()
            .filter(|f| f.iter().all(|i| (start..start + width).contains(i)))
            .count()
            != width - 2
        {
            return Err("missing cap faces".into());
        }
    }
    let left = pts[..width]
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let right = pts[end..]
        .iter()
        .map(|p| p[0])
        .fold(f64::INFINITY, f64::min);
    if left >= 0. || right <= 0. {
        return Err("joined arc caps".into());
    }
    use super::fidelity::decimal;
    Ok(((decimal(right)? - decimal(left)?)
        * Rational::new(30_000_000_000_i64.into(), 2547773.into()))
    .to_integer()
    .to_i64()
    .ok_or("gap overflow")?)
}

const ROUTES: [(&str, f64, f64, f64, f64); 7] = [
    ("bow-arc-opening", 0., -0.7, 12.05, 17.9),
    ("dorsal-exterior", 0., 8.1, -16.6, 16.6),
    ("ventral-exterior", 0., -3.25, -16.6, 16.6),
    ("port-inner-arc", -5.5, -1., -3., 7.),
    ("starboard-inner-arc", 5.5, -1., -3., 7.),
    ("port-outer-arc", -14.2, 0., -16.6, 16.6),
    ("starboard-outer-arc", 14.2, 0., -16.6, 16.6),
];

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a.abs()
}
fn axis(points: &[Point], faces: &[Face], sweep: &[Point]) -> Result<[i64; 3]> {
    let mut best = f64::NEG_INFINITY;
    let mut normal = [0.; 3];
    let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let normals = faces.iter().map(|&[i, j, k]| {
        let n = cross(sub(points[j], points[i]), sub(points[k], points[i]));
        let len = norm(n);
        n.map(|x| x / len)
    });
    for n in normals.chain(basis).chain(basis.map(|p| p.map(|v| -v))) {
        let margin = sweep
            .iter()
            .map(|&p| dot(p, n))
            .fold(f64::INFINITY, f64::min)
            - points
                .iter()
                .map(|&p| dot(p, n))
                .fold(f64::NEG_INFINITY, f64::max);
        // When the sweep is centred, prefer the positive axis of a mirror pair.
        if margin > best || (margin == best && n[0] > normal[0]) {
            best = margin;
            normal = n
        }
    }
    let v = normal.map(|x| (x * 1048576.).round_ties_even() as i64);
    let divisor = v.into_iter().fold(0, gcd);
    if divisor == 0 || best <= 0. {
        return Err("unseparated bow sweep".into());
    }
    Ok(v.map(|i| i / divisor))
}

pub(super) fn generate(pack: &Pack, reduced: bool) -> Result<Value> {
    if pack.key != "sh066" {
        return Err("arc route generation requires SH066".into());
    }
    let mut a = pack.assembly(reduced)?;
    spans(pack, &mut a, reduced)?;
    let fans = fit::references(pack, &a, reduced)?;
    let clouds = fans
        .iter()
        .enumerate()
        .map(|(i, f)| f.points(&a, i))
        .collect::<Result<Vec<_>>>()?;
    let mut rows = vec![];
    for (name, x, y, near, far) in ROUTES {
        let triangle = [[x - 0.035, y, far], [x + 0.035, y, far], [x, y + 0.07, far]];
        let travel = [0., 0., far - near];
        let sweep = [triangle, triangle.map(|p| sub(p, travel))].concat();
        let axes = clouds
            .iter()
            .zip(&fans)
            .map(|(p, f)| axis(p, &f.triangles, &sweep))
            .collect::<Result<Vec<_>>>()?;
        rows.push(json!({"name":name,"triangle":triangle,"travel":travel,"axes":axes}));
    }
    let mut report = json!({"supportCount":a.slots.len(),"routes":rows});
    let guards = routes::guards(&a, &report, false)?;
    for row in report["routes"].as_array_mut().ok_or("routes")? {
        row["clearanceMillimetres"] = guards[string(&row["name"])?].clone();
    }
    Ok(report)
}
