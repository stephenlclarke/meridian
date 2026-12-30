//! Independent clearance bounds. Use the extrema of each swept piece
//! once, instead of rebuilding the same box for every station triangle.
use super::*;
use crate::vectors::{cross, sub};

const PAD: f64 = 0.021;
pub type Bounds = [[f64; 2]; 3];
pub fn bounds(points: &[Point]) -> Bounds {
    std::array::from_fn(|i| extent(points.iter().map(|p| p[i])))
}
fn extent(iter: impl Iterator<Item = f64>) -> [f64; 2] {
    iter.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
        [lo.min(v), hi.max(v)]
    })
}
fn gap([lo, hi]: [f64; 2], [other_lo, other_hi]: [f64; 2]) -> f64 {
    (other_lo - hi).max(lo - other_hi) - PAD
}
pub fn sweep(groups: &[Bounds], station: &[Bounds], x: f64, from: f64, to: f64) -> f64 {
    let mut least = f64::INFINITY;
    for &[[x0, x1], y, [z0, z1]] in groups {
        let moving = [[x - x1, x - x0], y, [from.min(to) - z1, from.max(to) - z0]];
        for triangle in station {
            let separation = (0..3)
                .map(|i| gap(moving[i], triangle[i]))
                .fold(f64::NEG_INFINITY, f64::max);
            least = least.min(separation);
        }
    }
    least
}
pub fn aperture(vertices: &[Point], corners: &[Point], x: f64) -> f64 {
    let mut slack = f64::INFINITY;
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let [dx, dy, _] = sub(*b, *a);
        let length = dx.hypot(dy);
        for p in vertices {
            slack = slack.min((dx * (p[1] - a[1]) - dy * (x - p[0] - a[0])) / length - PAD);
        }
    }
    slack
}

// Error-free sum and remainder. The reference projections sum three
// individually rounded products before rounding the accumulated result.
fn split(a: f64, b: f64) -> (f64, f64) {
    let high = a + b;
    let t = high - a;
    (high, (a - (high - t)) + (b - t))
}
fn project([x, y, z]: Point, [a, b, c]: Point) -> f64 {
    let (s, e) = split(x * a, y * b);
    let (t, f) = split(s, z * c);
    let (tail, rest) = split(e, f);
    let (top, r) = split(t, tail);
    if r != 0.0 && r * rest > 0.0 && (top + 2. * r) - top == 2. * r {
        top + 2. * r
    } else {
        top
    }
}
fn normal([a, b, c]: Triangle) -> Option<Point> {
    let v = cross(sub(b, a), sub(c, a));
    let [x, y, z] = v;
    let (s, e) = split(x * x, y * y);
    let (q, f) = split(s, z * z);
    if q == 0. {
        return None;
    }
    let approx = q.sqrt();
    let error = x.mul_add(x, -x * x) + y.mul_add(y, -y * y) + z.mul_add(z, -z * z) + e + f;
    let length = approx + (approx.mul_add(-approx, q) + error) / (2. * approx);
    Some(v.map(|x| x / length))
}
fn strongest(piece: &mesh::Piece, opening: &Triangle, travel: f64) -> (f64, Point) {
    let mut best = (f64::NEG_INFINITY, [0.; 3]);
    let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for axis in axes
        .into_iter()
        .chain(piece.faces.iter().copied().filter_map(normal))
    {
        let swept = extent(
            piece
                .points
                .iter()
                .flat_map(|&p| [project(p, axis), project([p[0], p[1], p[2] + travel], axis)]),
        );
        let target = extent(opening.iter().map(|&p| project(p, axis)));
        let candidate = (gap(swept, target), axis);
        if candidate > best {
            best = candidate;
        }
    }
    best
}
pub fn channels(c: &Case, hull: &mesh::Hull) -> Result<Value> {
    let mut reports = Vec::new();
    for (i, raw) in c.triangles.iter().enumerate() {
        let opening: Triangle = serde_json::from_value(raw.clone())?;
        let mut limiting = (f64::INFINITY, usize::MAX, [0.; 3]);
        for (j, piece) in hull.pieces.iter().enumerate() {
            let (gap, axis) = strongest(piece, &opening, c.travel as f64);
            if gap < limiting.0 {
                limiting = (gap, j, axis);
            }
        }
        let (gap, piece, axis) = limiting;
        require(gap.is_finite() && gap > c.minimum, "channel clearance")?;
        let mut report = json!({});
        if c.hull == "SH019" {
            report["name"] = json!(
                ["upper loop", "negative lower loop", "positive lower loop"]
                    .get(i)
                    .ok_or("extra loop")?
            );
            require(
                gap > if i == 0 { 0.68 } else { 0.48 },
                "service loop clearance",
            )?;
        }
        report["triangleMetres"] = raw.clone();
        report["localTranslationMetres"] = json!([0, 0, c.travel]);
        report["minimumSeparatingGapMetres"] = gap.into();
        report["limitingPiece"] = piece.into();
        // The original Cartesian axes have integer zeros. Face normals use f64.
        report["axis"] = if axis == [0., 1., 0.] {
            json!([0, 1.0, 0])
        } else {
            json!(axis)
        };
        reports.push(report);
    }
    if reports.len() == 1 {
        Ok(reports.remove(0))
    } else {
        Ok(Value::Array(reports))
    }
}
