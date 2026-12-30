use super::{Raster, SIZE, V};
const S: usize = SIZE;
fn smooth(x: f32, a: f32, b: f32) -> f32 {
    let v = ((x - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}
pub(super) fn shadow(z: &[f32], i: usize) -> f32 {
    let mut out = 0.;
    for dist in [7, 17, 33] {
        let mut sum = 0.;
        for j in [i + dist * S, i - dist * S, i + dist, i - dist] {
            let d = z[j] - z[i];
            sum += smooth(d, 2.5, 19.) * (1. - smooth(d, 45., 78.));
        }
        out += sum / if dist < 20 { 12. } else { 19. };
    }
    out.min(0.58)
}

// Orthographic fit guarantees an empty border wider than the 84-pixel kernel.
pub(super) fn field(buf: &Raster) -> (Vec<f32>, Vec<u32>) {
    let mut distance = vec![0; S * S];
    let mut tmp = vec![0f32; S * S];
    let mut halo = tmp.clone();
    let mut weights = [0f64; 85];
    for (i, v) in weights.iter_mut().enumerate() {
        *v = (-0.5 / (21. * 21.) * ((i * i) as f64)).exp();
    }
    let sum = weights[0] + 2. * weights[1..].iter().sum::<f64>();
    weights.iter_mut().for_each(|v| *v /= sum);
    for x in 0..S {
        let mut count = 0usize;
        for y in 0..S {
            let i = y * S + x;
            if buf.hit[i] >= 0 {
                count += 1;
                distance[i] = (count * count) as u32;
            } else {
                count = 0;
            }
        }
        count = 0;
        for y in (0..S).rev() {
            let i = y * S + x;
            if buf.hit[i] >= 0 {
                count += 1;
                distance[i] = distance[i].min((count * count) as u32);
            } else {
                count = 0;
            }
        }
        // Sum the mask along each column first, rounding once per pass.
        let mut col = [0f64; S];
        for y in 84..S - 84 {
            if buf.hit[y * S + x] < 0 {
                continue;
            }
            col[y] += weights[0];
            for d in 1..=84 {
                col[y - d] += weights[d];
                col[y + d] += weights[d];
            }
        }
        for y in 0..S {
            tmp[y * S + x] = col[y] as f32;
        }
    }
    for y in 0..S {
        let row = &tmp[y * S..][..S];
        for x in 0..S {
            let mut sum = f64::from(row[x]) * weights[0];
            for d in 1..=84.min(x).min(S - 1 - x) {
                sum += (f64::from(row[x - d]) + f64::from(row[x + d])) * weights[d];
            }
            if x < 84 {
                for d in x + 1..=84 {
                    sum += f64::from(row[x + d]) * weights[d];
                }
            }
            if x >= S - 84 {
                for d in S - x..=84 {
                    sum += f64::from(row[x - d]) * weights[d];
                }
            }
            halo[y * S + x] = sum as f32;
        }
    }
    (halo, distance)
}
// Minimum of the column squared distances plus squared horizontal offset.
// Stop when even a zero column cannot improve the current minimum.
pub(super) fn edge(sq: &[u32], i: usize) -> f64 {
    let mut best = sq[i];
    let mut d = 1;
    while d * d < (best as usize) {
        best = best.min(sq[i - d].min(sq[i + d]) + (d * d) as u32);
        d += 1;
    }
    f64::from(best).sqrt()
}
pub(super) fn background(x: f32, y: f32, blur: f32) -> V {
    let s = S as f32;
    let t = ((x - (f64::from(s) * 0.51) as f32) / ((f64::from(s) * 0.36) as f32)).powi(2)
        + ((y - (f64::from(s) * 0.43) as f32) / ((f64::from(s) * 0.39) as f32)).powi(2);
    let halo = (-t * 2.5).exp();
    std::array::from_fn(|k| {
        [9., 13., 23.][k] + halo * [17., 28., 42.][k] + blur * [9., 4.5, 2.5][k]
    })
}
pub(super) fn rgba(x: f32, y: f32, v: V) -> [u8; 4] {
    let s = S as f32;
    let dist = |a: f32| ((a + 0.5 - s / 2.).abs() - (f64::from(s) * 0.277) as f32).max(0.);
    let alpha =
        0.5 - (f64::from(dist(x)).hypot(f64::from(dist(y))) as f32 - (f64::from(s) * 0.184) as f32);
    let a = (alpha * 255. + 0.5) as u8;
    if a == 0 {
        return [0; 4];
    }
    let [r, g, b] = v.map(|v| (v + 0.5) as u8);
    [r, g, b, a]
}
