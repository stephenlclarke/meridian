//! Rebuild SH018 from both original meshes, with the pinned support topology.
//! The facets list contains vertex IDs only. Re-certify it on each replay.
pub(crate) mod audit;
mod search;
mod upper;
use crate::{Point, Q, Z, mesh, surface};
use num_traits::ToPrimitive;
use search::{Face, Node, V, dot};
use serde_json::Value;
use std::{array::from_fn, error::Error, fs};

type ResultOf<T> = Result<T, Box<dyn Error>>;
const HULL: &str = "assets/fleet/sh018";
const RECEIPTS: &str = "integration/sh018-onager";
const RADIUS: f64 = 0.02;

fn input(name: &str) -> ResultOf<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let raw = fs::read(format!("{HULL}/{name}"))?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(format!("{HULL}/SOURCE-GEOMETRY.json"))?)?;
    let pin = &manifest["outputs"][name];
    if pin["bytes"] != raw.len()
        || pin["sha256"]
            != Sha256::digest(&raw)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
    {
        return Err(format!("unrecognised SH018 input {name}").into());
    }
    Ok(raw)
}

fn scale() -> Z {
    Z::from(1000) << 160usize
}

fn exact(p: V) -> Point {
    p.map(|coordinate| {
        let scaled = Q::from_float(coordinate).unwrap_or_default() * scale();
        assert!(coordinate.is_finite() && coordinate.abs() < 64. && scaled.is_integer());
        scaled.to_integer()
    })
}

struct Piece {
    fan: Vec<Face>,
    planes: Vec<(V, f64)>,
    supports: Vec<(Face, V)>,
    points: Vec<Point>,
    lower: V,
    higher: V,
}

fn piece(slot: u8, cloud: &[V], membership: &[u8], facets: &[[usize; 3]]) -> ResultOf<Piece> {
    let mut ids: Vec<_> = (0..cloud.len())
        .filter(|&i| membership[i] == slot)
        .collect();
    ids.sort_by(|&a, &b| {
        cloud[a]
            .partial_cmp(&cloud[b])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ids.dedup_by(|a, b| cloud[*a] == cloud[*b]);
    let points: Vec<_> = ids.iter().map(|&i| exact(cloud[i])).collect();
    let faces: Vec<_> = facets
        .iter()
        .filter(|f| membership[f[0]] == slot)
        .map(|f| f.map(|i| ids.iter().position(|&j| j == i).unwrap_or(usize::MAX)))
        .collect();
    if faces.is_empty() {
        return Err("missing topology".into());
    }
    surface::certify(&points, scale(), &faces)?;
    let edge = |op: fn(f64, f64) -> f64, init: f64| {
        from_fn(|axis| ids.iter().map(|&i| cloud[i][axis]).fold(init, op))
    };
    let mut result = Piece {
        lower: edge(f64::min, f64::INFINITY),
        higher: edge(f64::max, f64::NEG_INFINITY),
        fan: vec![],
        planes: vec![],
        supports: vec![],
        points,
    };
    for face in faces {
        let [a, b, c] = face.map(|i| &result.points[i]);
        let n = mesh::cross(&mesh::sub(b, a), &mesh::sub(c, a));
        let v = n
            .each_ref()
            .map(|component| (component / Z::from(1000000)).to_f64().unwrap_or_default());
        let length = dot(v, v).sqrt();
        let unit = v.map(|x| x / length);
        let triangle = face.map(|i| cloud[ids[i]]);
        let offset = ids
            .iter()
            .map(|&i| dot(unit, cloud[i]))
            .fold(f64::NEG_INFINITY, f64::max);
        result.planes.push((unit, offset));
        result.fan.push(triangle);
        let h = mesh::dot(&n, a);
        if result.points.iter().all(|q| mesh::dot(&n, q) <= h) {
            result.supports.push((triangle, unit));
        }
    }
    Ok(result)
}

fn split([a, b, c]: Face) -> [Face; 4] {
    let mid = |p: V, q: V| from_fn(|i| (p[i] + q[i]) / 2.);
    let (ab, bc, ac) = (mid(a, b), mid(b, c), mid(a, c));
    [[a, ab, ac], [ab, b, bc], [ac, bc, c], [ab, bc, ac]]
}

fn exposed(pieces: &[Piece], slot: usize) -> Vec<V> {
    let mut samples = Vec::new();
    for &(face, normal) in &pieces[slot].supports {
        let centres = split(face)
            .into_iter()
            .flat_map(split)
            .map(|[a, b, c]| from_fn(|i| (a[i] + b[i] + c[i]) / 3.));
        for base in centres.chain(face) {
            let p = from_fn(|i| base[i] + RADIUS * normal[i]);
            if pieces.iter().enumerate().all(|(j, other)| {
                j == slot
                    || other
                        .planes
                        .iter()
                        .any(|&(n, h)| dot(n, p) > h + RADIUS + 1e-8)
            }) {
                samples.push(p);
            }
        }
    }
    samples
}

// The rounded point must be outside every other piece by at least
// the original one-micrometre uncertainty. Only exact gaps grant clearance.
fn clear_of_other_pieces(pieces: &[Piece], slot: usize, point: &Point) -> bool {
    pieces.iter().enumerate().all(|(id, piece)| {
        if id == slot {
            return true;
        }
        let axes =
            (0..3).flat_map(|i| [-1., 1.].map(move |t| from_fn(|j| if i == j { t } else { 0. })));
        piece.planes.iter().map(|p| p.0).chain(axes).any(|axis| {
            let n = axis.map(|x| Z::from((x * 1048576.).round_ties_even() as i64));
            let Some(maximum) = piece.points.iter().map(|q| mesh::dot(&n, q)).max() else {
                return false;
            };
            let gap = mesh::dot(&n, point) - maximum;
            gap > Z::from(0)
                && (gap * 1_000_000_i64).pow(2) > (scale() * 20_001_i64).pow(2) * mesh::dot(&n, &n)
        })
    })
}

fn worst(tree: &Node, samples: &[V]) -> ResultOf<(usize, f64)> {
    let mut best = None;
    for (i, &sample) in samples.iter().enumerate() {
        let d = tree.hit(sample).0.sqrt();
        if best.is_none_or(|(_, old)| d > old) {
            best = Some((i, d));
        }
    }
    best.ok_or_else(|| "missing exposed samples".into())
}

fn measure(
    lod: &str,
    faces: &[Face],
    other: &[V],
    target: i64,
    pieces: &[Piece],
    samples: &[Vec<V>],
) -> ResultOf<()> {
    let report: Value = serde_json::from_slice(&fs::read(format!("{RECEIPTS}/SURFACE-FIT.json"))?)?;
    let difference: Value =
        serde_json::from_slice(&fs::read(format!("{RECEIPTS}/ORIGINAL-DIFFERENCE.json"))?)?;
    let tree = Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>());
    let exact_faces: Vec<_> = faces.iter().map(|f| f.map(exact)).collect();
    let (i, d) = worst(&tree, other)?;
    let lower = (d * 1000.) as i64 - 1;
    assert_eq!(difference[lod]["strictLowerMillimetres"], lower);
    assert!(
        (difference[lod]["sampledMetres"]
            .as_f64()
            .ok_or("missing distance")?
            - d)
            .abs()
            <= 1e-12
    );
    surface::verify_lower(&exact(other[i]), scale(), lower.into(), &exact_faces)?;
    let mut largest = vec![];
    let mut upper = 0;
    for (slot, piece) in pieces.iter().enumerate() {
        let expected = &report["pieces"][slot];
        assert_eq!(expected["exposedSamples"], samples[slot].len(), "{slot}");
        let row = &expected["sourceComparisons"][lod];
        let (index, d) = worst(&tree, &samples[slot])?;
        assert!(
            (row["largestExposedSample"]["metres"]
                .as_f64()
                .ok_or("missing sample")?
                - d)
                .abs()
                <= 1e-12,
            "sample {slot} {lod} {d}"
        );
        let mm = upper::millimetres(&tree, faces, target, &piece.fan);
        assert_eq!(row["fullPieceSurfaceUpperMillimetres"], mm, "{lod} {slot}");
        upper = upper.max(mm);
        largest.push((d, slot, index));
    }
    largest.sort_by(|a, b| b.0.total_cmp(&a.0));
    let summary = &report["summary"][lod];
    assert_eq!(summary["fullUpperMillimetres"], upper);
    // Symmetric pods can trade places within binary64 rounding. Verify
    // both winning samples and both historical witnesses independently.
    let mut certified = 0;
    for (rank, &(distance, slot, index)) in largest.iter().enumerate() {
        let record = &report["pieces"][slot]["sourceComparisons"][lod]["largestExposedSample"];
        let pin = record["certifiedLowerMillimetres"].as_i64();
        if rank >= 2 && pin.is_none() {
            continue;
        }
        let lower = (distance * 1000.) as i64 - 1;
        let point = exact(samples[slot][index]);
        assert!(clear_of_other_pieces(pieces, slot, &point));
        // Extra micrometre for floating point construction of the rounded sample.
        surface::verify_lower(
            &point,
            scale() / 1000,
            (lower * 1000 + 1).into(),
            &exact_faces,
        )?;
        if let Some(pin) = pin {
            assert_eq!(pin, lower);
            assert!(distance + 1e-12 >= largest[1].0);
            certified += 1;
        }
    }
    assert_eq!(certified, 2);
    assert_eq!(
        summary["largestSample"]["certifiedLowerMillimetres"],
        (largest[0].0 * 1000.) as i64 - 1
    );
    println!(
        "SH018 {lod}: 26 pieces, {upper} mm upper bound, {lower} mm opposite mesh lower bound"
    );
    Ok(())
}

pub(super) fn verify() -> ResultOf<()> {
    let cloud: Vec<_> = input("source.vertices")?[16..]
        .as_chunks::<24>()
        .0
        .iter()
        .map(|chunk| from_fn(|i| f64::from_le_bytes(chunk.as_chunks::<8>().0[i])))
        .collect();
    let membership = input("source-piece-membership.bin")?;
    assert_eq!(cloud.len(), 2132);
    assert_eq!(membership.len(), cloud.len());
    let faces: Vec<Face> = input("source-triangles.bin")?
        .as_chunks::<12>()
        .0
        .iter()
        .map(|chunk| from_fn(|i| cloud[u32::from_le_bytes(chunk.as_chunks::<4>().0[i]) as usize]))
        .collect();
    assert_eq!(faces.len(), 4100);
    let facets = include_str!("facets.txt")
        .lines()
        .map(|line| {
            let ids = line
                .split_ascii_whitespace()
                .map(str::parse)
                .collect::<Result<Vec<usize>, _>>()?;
            if ids.len() != 3
                || ids
                    .iter()
                    .any(|&i| i >= cloud.len() || membership[i] != membership[ids[0]])
            {
                return Err("invalid facet".into());
            }
            Ok([ids[0], ids[1], ids[2]])
        })
        .collect::<ResultOf<Vec<_>>>()?;
    let pieces = (0..26)
        .map(|i| piece(i, &cloud, &membership, &facets))
        .collect::<ResultOf<Vec<_>>>()?;
    let samples: Vec<_> = (0..26).map(|slot| exposed(&pieces, slot)).collect();
    measure(
        "detailed",
        &faces[..3864],
        &cloud[1992..],
        150,
        &pieces,
        &samples,
    )?;
    measure(
        "native",
        &faces[3864..],
        &cloud[..1992],
        300,
        &pieces,
        &samples,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_tetrahedron_requires_a_closed_fan_and_separate_neighbours() -> ResultOf<()> {
        let points = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let facets = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        let build = |faces: &[[usize; 3]]| piece(0, &points, &[0; 4], faces);
        assert!(build(&facets[..3]).is_err());
        let pieces = [build(&facets)?, build(&facets)?];
        let samples = exposed(&pieces[..1], 0);
        assert_eq!(samples.len(), 76);
        assert!(!clear_of_other_pieces(&pieces, 0, &exact(samples[0])));
        assert!(clear_of_other_pieces(&pieces, 0, &exact([3., 3., 3.])));
        let faces = &pieces[0].fan;
        let tree = Node::build(&mut faces.iter().copied().enumerate().collect::<Vec<_>>());
        assert!((worst(&tree, &samples)?.1 - RADIUS).abs() < 1e-12);
        assert_eq!(upper::millimetres(&tree, faces, 150, faces), 21);
        Ok(())
    }
}
