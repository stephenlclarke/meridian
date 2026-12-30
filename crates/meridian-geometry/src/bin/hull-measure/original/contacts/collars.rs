//! Closed hoops have two surfaces along a bore ray. Count both without
//! relaxing the odd-parity rule for material overlap witnesses.
use super::super::{Pair, Pieces};
use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Bores {
    collars_per_level: usize,
    collar_axis_clearance_millimetres: Pieces<i64>,
}
pub(super) fn bores(m: &Mesh, rings: &[usize]) -> Result<Bores> {
    let h = m.hull;
    let (axes, y, z): (&[(&str, i64)], i64, i64) = if rings.len() == 1 {
        (&[("structural hoop", 0)], 0, -5989)
    } else {
        (&[("port", -8), ("central", 0), ("starboard", 8)], -2, 17011)
    };
    for (range, faces) in [
        (0..h.split, &h.faces.detailed),
        (h.split..h.vertices.len(), &h.faces.native),
    ] {
        let pieces = solids(range, faces, rings)?;
        for ((_, x), &i) in axes.iter().zip(rings) {
            let q = [x * 1000 + 13, y * 1000, z].map(|v| &m.scale * v);
            let faces = pieces[i]
                .iter()
                .map(|&f| m.triangle(f).map(|v| v.map(|x| x * 1000)))
                .collect::<Vec<_>>();
            if contact::ray_counts(&q, &faces)?
                .iter()
                .any(|&v| v < 2 || v % 2 != 0)
            {
                return Err("changed bore parity".into());
            }
        }
    }
    let mut floors = vec![];
    for (i, &(name, x)) in axes.iter().enumerate() {
        let mut floor = i64::MAX;
        for (j, (a, b)) in [
            (2, 1),
            (1, 2),
            (-1, 2),
            (-2, 1),
            (-2, -1),
            (-1, -2),
            (1, -2),
            (2, -1),
        ]
        .into_iter()
        .enumerate()
        {
            let (_, ids) = h.groups.get(i * 8 + j).ok_or("missing collar span")?;
            let distance: Z = ids
                .iter()
                .map(|&k| {
                    let v = &m.points[k];
                    (&v[0] - &m.scale * x) * a + (&v[1] - &m.scale * y) * b
                })
                .min()
                .ok_or("empty collar")?;
            if distance <= Z::from(0) {
                return Err("span enters axis".into());
            }
            let mm = distance * Z::from(1000);
            let gap = ((&mm * &mm) / (&m.scale * &m.scale * Z::from(a * a + b * b)))
                .sqrt()
                .to_i64()
                .ok_or("invalid axis clearance")?
                - 21;
            floor = floor.min(gap)
        }
        floors.push((name.to_owned(), floor))
    }
    Ok(Bores {
        collars_per_level: rings.len(),
        collar_axis_clearance_millimetres: Pieces(floors),
    })
}
#[derive(Deserialize)]
struct Local {
    #[serde(rename = "pointMetres")]
    point: Vertex,
    parts: BTreeMap<String, Support>,
}
type Joints = BTreeMap<String, Local>;
pub(super) fn frame<'a>(
    h: &'a Hull,
    dir: &Path,
    order: &[Vec<String>; 2],
    sweep: impl Iterator<Item = Vertex>,
) -> Result<(Mesh<'a>, Proof)> {
    let j: Pair<Joints> = serde_json::from_slice(&fs::read(dir.join("ORIGINAL-JOINTS.json"))?)?;
    let centre = [0.137, 0.232, 0.013];
    let bindings = [&j.detailed, &j.native];
    let m = Mesh::new(
        h,
        sweep
            .chain(bindings.iter().flat_map(|b| b.values().map(|p| p.point)))
            .chain([centre]),
    )?;
    let mut parity = [[0; 2]; 2];
    let hull = &h
        .groups
        .iter()
        .find(|v| v.0 == "pressure-hull")
        .ok_or("missing core")?
        .1;
    for (i, (range, faces)) in [
        (0..h.split, &h.faces.detailed),
        (h.split..h.vertices.len(), &h.faces.native),
    ]
    .into_iter()
    .enumerate()
    {
        let parts = solids(range, faces, &[1])?;
        let ring = parts.get(1).ok_or("missing frame")?;
        if !faces.windows(ring.len()).any(|v| v == ring) {
            return Err("discontinuous frame".into());
        }
        if bindings[i].len() != order[i].len() {
            return Err("wrong joint set".into());
        }
        for name in &order[i] {
            let joint = bindings[i].get(name).ok_or("missing joint")?;
            if joint.parts.len() != 2 {
                return Err("expected two sides".into());
            }
            let q = contact::integer(&exact(joint.point)?, &m.scale);
            for (label, s) in &joint.parts {
                if label != "roll-frame" {
                    m.support(&q, faces, label, s)?;
                    continue;
                }
                let [a, b] = s.face_range;
                let range = faces.get(a..b).ok_or("invalid roll-frame face range")?;
                if range.iter().any(|f| !ring.contains(f))
                    || contact::inside(
                        &q,
                        &range.iter().map(|&f| m.triangle(f)).collect::<Vec<_>>(),
                    )? != s.hit_counts_above_below
                {
                    return Err("wrong frame contact".into());
                }
            }
        }
        let tris = faces
            .iter()
            .filter(|f| f.iter().all(|v| hull.binary_search(v).is_ok()))
            .map(|&f| m.triangle(f))
            .collect::<Vec<_>>();
        parity[i] = contact::inside(&contact::integer(&exact(centre)?, &m.scale), &tris)?;
    }
    Ok((
        m,
        Proof::Frame {
            roll_frame_euler_characteristic: Pair {
                detailed: 0,
                native: 0,
            },
            pressure_hull_centre_parity: Pair {
                detailed: parity[0],
                native: parity[1],
            },
            original_overlaps: Pair {
                detailed: order[0].clone(),
                native: order[1].clone(),
            },
        },
    ))
}
