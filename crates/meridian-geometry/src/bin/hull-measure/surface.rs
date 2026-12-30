//! Outward bounds for rounded support fans and whole-face comparisons.
use crate::mesh::{Index, Point, Triangle, cross, distance, dot, sub};
use num_bigint::BigInt as Z;
use num_traits::Zero;
use std::array::from_fn;
use std::collections::BTreeSet;

const GRID: i64 = 1 << 20;
const DEPTH: u8 = 6;

// The independent strict lower witness must clear every source triangle.
// A face exactly at the reported threshold fails, even at a shared edge.
pub fn verify_lower(
    point: &Point,
    scale: Z,
    mm: Z,
    faces: &[Triangle],
) -> Result<(), &'static str> {
    if scale <= Z::zero() || faces.is_empty() {
        return Err("invalid lower witness");
    }
    let limit = (scale * mm).pow(2);
    for face in faces {
        let d = distance(point, face);
        if d.0 * 1_000_000 <= &limit * d.1 {
            return Err("strict lower bound reaches the surface");
        }
    }
    Ok(())
}

pub fn certify(points: &[Point], scale: Z, faces: &[[usize; 3]]) -> Result<(), &'static str> {
    if points.is_empty() || faces.is_empty() || scale <= Z::zero() {
        return Err("empty or invalid fan");
    }
    let sum: Point = from_fn(|i| points.iter().map(|p| &p[i]).sum());
    let diameter: Z = (0..3)
        .map(|i| {
            let axis = points.iter().map(|p| &p[i]);
            axis.clone().max().cloned().unwrap_or_default()
                - axis.min().cloned().unwrap_or_default()
        })
        .sum();
    let mut edges = BTreeSet::new();
    for &[a, b, c] in faces {
        if a.max(b).max(c) >= points.len() {
            return Err("fan vertex out of bounds");
        }
        let normal = cross(&sub(&points[b], &points[a]), &sub(&points[c], &points[a]));
        let plane = dot(&normal, &points[a]);
        let radial = &plane * points.len() - dot(&normal, &sum);
        if radial <= Z::zero() {
            return Err("fan is not outward");
        }
        for p in points {
            let excess = dot(&normal, p) - &plane;
            if excess > Z::zero()
                && excess * points.len() * &diameter * 1_000_000 >= &radial * &scale
            {
                return Err("radial error reaches one micrometre");
            }
        }
        for edge in [(a, b), (b, c), (c, a)] {
            if !edges.insert(edge) {
                return Err("duplicate fan edge");
            }
        }
    }
    if edges.iter().any(|&(a, b)| !edges.contains(&(b, a))) {
        return Err("open fan");
    }
    Ok(())
}

// Python // rounds negative coordinates towards minus infinity.
pub fn centre([a, b, c]: &Triangle) -> Point {
    from_fn(|i| {
        let n = &a[i] + &b[i] + &c[i];
        if n < Z::zero() { (n - 2) / 3 } else { n / 3 }
    })
}
pub fn subdivide([a, b, c]: Triangle) -> [Triangle; 4] {
    let midpoint = |p: &Point, q: &Point| -> Point { from_fn(|i| (&p[i] + &q[i]) >> 1) };
    let (ab, bc, ac) = (midpoint(&a, &b), midpoint(&b, &c), midpoint(&a, &c));
    [
        [a, ab.clone(), ac.clone()],
        [ab.clone(), b, bc.clone()],
        [ac.clone(), bc.clone(), c],
        [ab, bc, ac],
    ]
}

fn patch(index: &Index, triangle: Triangle, target: &Z, depth: u8, upper: &mut Z) {
    let face = index.nearest(&centre(&triangle)).faces[0];
    let reference = &index.triangles[face];
    // One fixed convex reference bounds the entire patch by its three corners.
    let squared = triangle
        .iter()
        .map(|p| distance(p, reference).ceil())
        .max()
        .unwrap_or_default();
    let margin = 2 * (i64::from(depth) + 4) + 2 + (GRID + 49) / 50;
    let cutoff = target - margin;
    if depth < DEPTH && (cutoff < Z::zero() || squared > &cutoff * &cutoff) {
        for child in subdivide(triangle) {
            patch(index, child, target, depth + 1, upper);
        }
    } else {
        let bound = squared.sqrt() + 1 + margin;
        if bound > *upper {
            *upper = bound
        }
    }
}

pub fn full_upper(index: &Index, triangles: Vec<Triangle>, target_mm: i64) -> Z {
    let target = Z::from(target_mm) * GRID / 1000;
    let mut upper = Z::zero();
    for triangle in triangles {
        patch(index, triangle, &target, 0, &mut upper)
    }
    (upper * 1000 + GRID - 1) / GRID
}

pub fn threshold(index: &Index, samples: Vec<Point>, target: i64) -> Result<i64, &'static str> {
    let mut lower = Z::zero();
    for p in samples {
        let d = index.nearest(&p).distance;
        let squared: Z = d.0 * 1_000_000 / (d.1 * GRID * GRID);
        lower = lower.max(squared.sqrt());
    }
    let refined: Z = (lower / 250 + 3) * 250;
    Ok(target.max(i64::try_from(refined).map_err(|_| "threshold out of range")?))
}
