use super::V;
pub(super) fn dot(a: V, b: V) -> f32 {
    a[2].mul_add(b[2], a[1].mul_add(b[1], a[0] * b[0]))
}
pub(super) fn unit(v: V) -> V {
    let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-8);
    v.map(|x| x / d)
}
pub(super) fn camera([x, y, z]: [f64; 3]) -> [V; 3] {
    let (a, b) = x.sin_cos();
    let (c, d) = y.sin_cos();
    let (e, f) = z.sin_cos();
    [
        [f * d, f * c * a - e * b, f * c * b + e * a],
        [e * d, e * c * a + f * b, e * c * b - f * a],
        [-c, d * a, d * b],
    ]
    .map(|row| row.map(|v| v as f32))
}
pub(super) fn rotate(p: V, c: &[V; 3]) -> V {
    let [x, y, z] = c.map(|r| dot(r, p));
    [x, -y, z]
}
pub(super) fn project(points: &[V], c: &[V; 3], size: f32) -> Vec<V> {
    let mut xyz = points.iter().map(|&v| rotate(v, c)).collect::<Vec<_>>();
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in &xyz {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let scale = size * 0.81 / (hi[0] - lo[0]);
    for p in &mut xyz {
        for i in 0..2 {
            p[i] = (p[i] - (lo[i] + hi[i]) / 2.) * scale + size * [0.50, 0.495][i];
        }
    }
    xyz
}
pub(super) fn normals(points: &[V], faces: &[[usize; 3]]) -> Vec<V> {
    let mut out = vec![[0.; 3]; points.len()];
    for k in 0..3 {
        for f in faces {
            let [a, b, c] = f.map(|j| points[j]);
            for (i, value) in out[f[k]].iter_mut().enumerate() {
                let j = (i + 1) % 3;
                let l = (i + 2) % 3;
                *value += (b[j] - a[j]) * (c[l] - a[l]) - (b[l] - a[l]) * (c[j] - a[j]);
            }
        }
    }
    out.into_iter().map(unit).collect()
}
pub(super) fn interpolate(p: &[V], [i, j, k]: [usize; 3], [a, b]: [f32; 2]) -> V {
    std::array::from_fn(|t| p[i][t] * (1. - (a + b)) + p[j][t] * a + p[k][t] * b)
}
