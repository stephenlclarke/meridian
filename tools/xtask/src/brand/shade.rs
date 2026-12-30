use super::{V, unit};
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn span(x: f64, a: f64, b: f64) -> f64 {
    let v = ((x - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}
fn panel(x: f32, y: f32, p: f64) -> [f64; 4] {
    let t = y as f64 / (p * 0.71);
    let row = t.floor();
    let s = x as f64 / p + row.rem_euclid(2.) * 0.47;
    let u = s.rem_euclid(1.);
    let v = t.rem_euclid(1.);
    let edge = u.min(1. - u).min(v.min(1. - v) * 0.71);
    let dx = (u - 0.085).abs().min((u - 0.915).abs());
    let dy = (v - 0.12).abs().min((v - 0.88).abs()) * 0.71;
    [
        1. - span(edge, 0.012, 0.028),
        span(edge, 0.022, 0.035) * (1. - span(edge, 0.039, 0.058)),
        ((s.floor() * 17. + row * 11.).rem_euclid(13.) - 6.) / 160.,
        1. - span((dx * dx + dy * dy).sqrt(), 0.011, 0.023),
    ]
}
fn detail([x, y, z]: V, n: V, material: u8) -> [f64; 4] {
    let p = if material.is_multiple_of(2) { 26. } else { 19. };
    let w = n.map(|x| x.abs().powf(6.));
    let w = w.map(|v| (v / w.iter().sum::<f32>().max(1e-8)) as f64);
    let a = panel(z + 0.12 * y, y, p);
    let b = panel(x + 0.14 * z, z, p);
    let c = panel(x + 0.10 * y, y, p);
    std::array::from_fn(|i| a[i] * w[0] + b[i] * w[1] + c[i] * w[2])
}
const PALETTE: [V; 6] = [
    [188., 183., 170.],
    [12., 73., 76.],
    [167., 144., 115.],
    [13., 41., 47.],
    [198., 205., 197.],
    [23., 105., 108.],
];
const LIGHTS: [(V, V, f32, f32, f32); 4] = [
    ([-0.50, -0.72, 0.58], [1., 0.91, 0.76], 0.74, 0.53, 28.),
    ([0.58, 0.32, 0.42], [0.64, 0.80, 1.], 0.28, 0.19, 35.),
    ([-0.44, -0.65, -0.31], [1., 0.57, 0.22], 0.19, 0.58, 20.),
    ([0.45, -0.12, -0.85], [0.35, 0.66, 0.84], 0.11, 0.28, 28.),
];

fn square(x: f32) -> f32 {
    x * x
}
pub(super) fn shade(position: V, normal: V, n: V, m: u8, shadow: f32, edge: f64) -> V {
    let [seam, shine, shift, fastener] = detail(position, normal, m);
    let tint = (1. - 0.49 * seam - 0.25 * fastener + 1.9 * shift) * f64::from(1. - 0.56 * shadow);
    let colour = PALETTE[m as usize].map(|v| (f64::from((v / 255.).powf(2.2)) * tint) as f32);
    let mut out: V = std::array::from_fn(|i| colour[i] * [0.17, 0.20, 0.27][i]);
    let facing = |d| dot(n, unit(d)).max(0.);
    let r = 1. - n[2];
    for (direction, lamp, intensity, spec, power) in LIGHTS {
        let d = unit(direction);
        let diffuse = dot(n, d).max(0.);
        let gloss = facing([d[0], d[1], d[2] + 1.]).powf(power);
        let rim = if d[2] < 0. { r.powf(2.7) } else { 1. };
        for i in 0..3 {
            out[i] += lamp[i]
                * (colour[i] * diffuse * intensity
                    + gloss * rim * spec * (0.35 + colour[i] * 0.65));
        }
    }
    let glow = shine * f64::from(0.014 + 0.073 * facing([-0.6, -0.7, 0.6])) + 0.013 * fastener;
    let gold = square(facing([-0.43, -0.79, -0.22])) * r.powf(3.);
    let [a, b, _] = n.map(|v| 2. * v * n[2]);
    let warm = (-square((a + 0.29) / 0.71) - square((b + 0.46) / 0.18)).exp();
    let cool = (-square((a - 0.70) / 0.23) - square((b - 0.24) / 0.68)).exp();
    let strip = f64::from(warm * 0.21 + cool * 0.075) * (1. - 0.75 * seam);
    let brush = ((position[2] * 11.2 + position[1] * 2.5).sin() + (position[2] * 3.9).sin()) / 2.;
    let lit = facing([-0.6, -0.79, 0.07]);
    let amber = (f64::from(0.70 * lit.powf(1.8))
        * (-(edge - 1.) / 3.7).exp()
        * f64::from(r.powf(0.7))
        * f64::from(1. - 0.6 * shadow))
    .clamp(0., 0.55);
    std::array::from_fn(|i| {
        let mut v = (f64::from(out[i]) + f64::from([0.98f32, 0.88, 0.69][i]) * glow) as f32;
        v += gold * [1.03, 0.385, 0.095][i];
        v = (f64::from(v) + strip * f64::from([0.94f32, 0.87, 0.79][i])) as f32;
        v *= 1. + 0.022 * brush;
        let metallic = (1.055 * v.max(0.).powf(1. / 2.4) - 0.055).clamp(0., 1.) * 255.;
        (f64::from(metallic) * (1. - amber) + [255., 177., 93.][i] * amber) as f32
    })
}
