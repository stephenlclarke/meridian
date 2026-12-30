//! Exact contacts for the authored opening, joint and SH028 docking controls.
use crate::mesh::{self, cross, dot, sub};
use num_bigint::BigInt as Z;
use num_rational::BigRational as Q;
use num_traits::{One, Zero};
use std::array::from_fn;
pub type Point = [Q; 3];
pub type Face = [Point; 3];
pub type Bounds = [Point; 2];
const GUARD_MM: i32 = 21;

pub fn bounds(points: &[Point]) -> Result<Bounds, &'static str> {
    let first = points.first().ok_or("empty support")?;
    let mut result = [first.clone(), first.clone()];
    for p in &points[1..] {
        for (i, x) in p.iter().enumerate() {
            if x < &result[0][i] {
                result[0][i] = x.clone()
            }
            if x > &result[1][i] {
                result[1][i] = x.clone()
            }
        }
    }
    Ok(result)
}

// All points in a sweep share an exact denominator. Keep products integral
// until the final square root, including the strict positive-gap decision.
pub fn clearance(
    piece: &[mesh::Point],
    obstacle: &[mesh::Point],
    axis: &mesh::Point,
    scale: &Z,
) -> Result<Z, &'static str> {
    let norm = dot(axis, axis);
    if norm.is_zero() || scale <= &Z::zero() {
        return Err("invalid separating axis or scale");
    }
    let near = obstacle
        .iter()
        .map(|p| dot(p, axis))
        .min()
        .ok_or("empty obstacle")?;
    let far = piece
        .iter()
        .map(|p| dot(p, axis))
        .max()
        .ok_or("empty support")?;
    if near <= far {
        return Err("opening sweep misses a separating plane");
    }
    let mm = (near - far) * Z::from(1000);
    Ok(((&mm * &mm) / (norm * scale * scale)).sqrt() - GUARD_MM)
}

pub fn tetra([a, b, c, d, p]: [mesh::Point; 5]) -> bool {
    let [u, v, w, x] = [b, c, d, p].map(|q| sub(&q, &a));
    let volume = dot(&u, &cross(&v, &w));
    let i = dot(&x, &cross(&v, &w));
    let j = dot(&u, &cross(&x, &w));
    let k = dot(&u, &cross(&v, &x));
    let l = &volume - &i - &j - &k;
    !volume.is_zero() && [i, j, k, l].iter().all(|n| n.sign() == volume.sign())
}

pub fn weights([[ax, ay], [bx, by], [cx, cy]]: [[&Q; 2]; 3], x: &Q, y: &Q) -> Option<Point> {
    let det = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if det.is_zero() {
        return None;
    }
    let u = ((x - ax) * (cy - ay) - (y - ay) * (cx - ax)) / &det;
    let v = ((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / det;
    Some([Q::one() - &u - &v, u, v])
}

pub fn inside(point: &mesh::Point, faces: &[mesh::Triangle]) -> Result<[usize; 2], &'static str> {
    let counts = ray_counts(point, faces)?;
    if counts.iter().any(|n| n % 2 == 0) {
        return Err("left the source volume");
    }
    Ok(counts)
}

pub fn ray_counts(
    point: &mesh::Point,
    faces: &[mesh::Triangle],
) -> Result<[usize; 2], &'static str> {
    let mut counts = [0; 2];
    for face in faces {
        // Translate to the query point, then compare signed XZ areas. No
        // division, floating-point tolerance or rounding at the boundary.
        let [a, b, c] = face.each_ref().map(|p| sub(p, point));
        let area = |a: &mesh::Point, b: &mesh::Point| &a[0] * &b[2] - &a[2] * &b[0];
        let weights = [area(&b, &c), area(&c, &a), area(&a, &b)];
        let det: Z = weights.iter().sum();
        if det.is_zero()
            || weights
                .iter()
                .any(|n| !n.is_zero() && n.sign() != det.sign())
        {
            continue;
        }
        if weights.iter().any(Zero::is_zero) {
            return Err("parity ray hit a source edge");
        }
        let height = &weights[0] * &a[1] + &weights[1] * &b[1] + &weights[2] * &c[1];
        if height.is_zero() {
            return Err("lies on a source face");
        }
        counts[usize::from(height.sign() != det.sign())] += 1;
    }
    Ok(counts)
}

pub fn station(
    pieces: &[Bounds],
    boxes: &[Bounds],
    x: Q,
    mut travel: [Q; 2],
) -> Result<Z, &'static str> {
    travel.sort();
    let mut best = None;
    for [lo, hi] in pieces {
        let low = [&x - &hi[0], lo[1].clone(), &travel[0] - &hi[2]];
        let high = [&x - &lo[0], hi[1].clone(), &travel[1] - &lo[2]];
        for [start, end] in boxes {
            let gaps: [Q; 3] = from_fn(|i| (&start[i] - &high[i]).max(&low[i] - &end[i]));
            let gap = gaps.into_iter().max().ok_or("empty axes")?;
            if best.as_ref().is_none_or(|b| &gap < b) {
                best = Some(gap)
            }
        }
    }
    Ok((best.ok_or("empty station or hull")? * Z::from(1000))
        .floor()
        .to_integer()
        - GUARD_MM)
}

pub fn lip(
    triangle: &Face,
    vertex: &Point,
    actor_x: Q,
    [start, end]: [Q; 2],
) -> Result<(Q, Point, Point), &'static str> {
    let z = &triangle[0][2];
    if triangle.iter().any(|p| &p[2] != z) {
        return Err("wrong SH028 lip plane");
    }
    if start == end {
        return Err("no strict source lip crossing");
    }
    let t = (z + &vertex[2] - &start) / (end - start);
    let point = [actor_x - &vertex[0], vertex[1].clone(), z.clone()];
    let w = weights(
        triangle.each_ref().map(|p| [&p[0], &p[1]]),
        &point[0],
        &point[1],
    );
    match w {
        Some(w) if t > Q::zero() && t < Q::one() && w.iter().all(|n| n > &Q::zero()) => {
            Ok((t, point, w))
        }
        _ => Err("no strict source lip crossing"),
    }
}

// One exact lattice for the whole predicate. Converting each mesh separately
// would change the physical separation when the denominators differ.
pub fn scale<'a>(points: impl Iterator<Item = &'a Point>) -> Z {
    let mut scale = Z::one();
    for value in points.flatten() {
        let d = value.denom();
        if !d.is_one() && &scale % d != Z::zero() {
            scale *= Q::new(scale.clone(), d.clone()).denom();
        }
    }
    scale
}

pub fn integer(point: &Point, scale: &Z) -> mesh::Point {
    point.each_ref().map(|q| q.numer() * (scale / q.denom()))
}
