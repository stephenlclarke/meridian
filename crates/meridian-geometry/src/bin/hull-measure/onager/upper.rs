//! Each patch uses a single reference triangle. Its three integer convex
//! witnesses bound the whole patch, regardless of floating-point face ties.
use super::search::{Face, Node, V, difference, dot};
use std::array::from_fn;

const GRID: i64 = 1 << 20;
type Grid = [i64; 3];

fn lattice(p: V) -> Grid {
    p.map(|n| (n * GRID as f64).round_ties_even() as i64)
}

fn coordinates(p: Grid) -> V {
    p.map(|x| x as f64 / GRID as f64)
}

fn weights(p: V, [a, b, c]: Face) -> [i64; 3] {
    let q = super::search::closest(p, [a, b, c]);
    let (u, v, r) = (difference(b, a), difference(c, a), difference(q, a));
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let (ru, rv) = (dot(u, r), dot(v, r));
    let inv = 1. / (uu * vv - uv * uv);
    let y = (vv * ru - uv * rv) * inv;
    let z = (uu * rv - uv * ru) * inv;
    let x = (1. - y - z).clamp(0., 1.);
    let y = y.clamp(0., 1. - x);
    let x = (x * GRID as f64).floor() as i64;
    let y = (y * GRID as f64).floor() as i64;
    [x, y, GRID - x - y]
}
fn witness_distance(p: Grid, face: Face, vertices: [Grid; 3]) -> i64 {
    let [a, b, c] = weights(coordinates(p), face);
    (0..3)
        .map(|i| {
            let q = (vertices[0][i] * a + vertices[1][i] * b + vertices[2][i] * c).div_euclid(GRID);
            (p[i] - q).pow(2)
        })
        .sum()
}

fn bound<const ROUNDED: bool>(
    limit: u8,
    ties: &[[i64; 5]],
    tree: &Node,
    faces: &[Face],
    target: i64,
    patch: [Grid; 3],
    depth: u8,
) -> i64 {
    let [a, b, c] = patch;
    let centre = from_fn(|i| (a[i] + b[i] + c[i]) as f64 / (3 * GRID) as f64);
    let (distance, mut id) = tree.hit(centre);
    if !ties.is_empty() {
        let key = [
            i64::from(depth),
            a[0] + b[0] + c[0],
            a[1] + b[1] + c[1],
            a[2] + b[2] + c[2],
        ];
        if let Some(row) = ties.iter().find(|t| t[..4] == key) {
            id = row[4] as usize;
            assert!(
                (super::search::distance_squared(centre, faces[id]) - distance).abs() <= 1e-8,
                "invalid face tie"
            );
        }
    }
    let face = faces[id];
    let vertices = face.map(lattice);
    let square = patch
        .map(|p| witness_distance(p, face, vertices))
        .into_iter()
        .max()
        .unwrap_or_default();
    let margin = 2 * (i64::from(depth) + 4) + 2 + if ROUNDED { (GRID + 49) / 50 } else { 0 };
    let cutoff = target - margin;
    if depth == limit || (cutoff >= 0 && square <= cutoff * cutoff) {
        return square.isqrt() + 1 + margin;
    }
    let mid = |a: Grid, b: Grid| from_fn(|i| (a[i] + b[i]).div_euclid(2));
    let (ab, ac, bc) = (mid(a, b), mid(a, c), mid(b, c));
    [[a, ab, ac], [ab, b, bc], [ac, bc, c], [ab, bc, ac]]
        .into_iter()
        .map(|child| bound::<ROUNDED>(limit, ties, tree, faces, target, child, depth + 1))
        .max()
        .unwrap_or_default()
}

pub(super) fn millimetres(tree: &Node, faces: &[Face], target: i64, fan: &[Face]) -> i64 {
    replay(tree, faces, target, fan, &[], 6)
}
pub(super) fn replay(
    tree: &Node,
    faces: &[Face],
    target: i64,
    fan: &[Face],
    ties: &[[i64; 5]],
    limit: u8,
) -> i64 {
    let maximum = fan
        .iter()
        .map(|f| {
            bound::<true>(
                limit,
                ties,
                tree,
                faces,
                target * GRID / 1000,
                f.map(lattice),
                0,
            )
        })
        .max()
        .unwrap_or_default();
    (maximum * 1000 + GRID - 1) / GRID
}

/// Bound direct mesh distances without the support union's rounding allowance.
pub fn direct(
    tree: &Node,
    faces: &[Face],
    target: i64,
    patches: &[Face],
    ties: &[[i64; 5]],
) -> i64 {
    let maximum = patches
        .iter()
        .map(|f| {
            bound::<false>(
                6,
                ties,
                tree,
                faces,
                target * GRID / 1000,
                f.map(lattice),
                0,
            )
        })
        .max()
        .unwrap_or_default();
    (maximum * 1000 + GRID - 1) / GRID
}
