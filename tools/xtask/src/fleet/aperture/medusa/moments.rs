//! Independent second-order quadrature over surface stock and solid boxes.
use super::*;

#[derive(Default)]
pub(super) struct Moments {
    mass: f64,
    first: Point,
    second: [f64; 9],
}
impl Moments {
    fn sample(&mut self, m: f64, p: Point) {
        self.mass += m;
        for (i, &x) in p.iter().enumerate() {
            self.first[i] += m * x;
            for (j, &y) in p.iter().enumerate() {
                self.second[3 * i + j] += m * x * y;
            }
        }
    }
    pub(super) fn solid(&mut self, m: f64, c: Point, d: Point) {
        for p in finite::corners(c, d.map(|x| x / 12f64.sqrt())) {
            self.sample(m / 8., p)
        }
    }
    pub(super) fn properties(&self) -> (Point, [f64; 9]) {
        let c = self.first.map(|x| x / self.mass);
        let trace = self.second[0] + self.second[4] + self.second[8];
        (
            c,
            from_fn(|i| {
                let shift = if i % 4 == 0 {
                    trace - self.mass * dot(c, c)
                } else {
                    0.
                };
                shift - self.second[i] + self.mass * c[i / 3] * c[i % 3]
            }),
        )
    }
    fn compare(&self, target: &Value) -> Result<()> {
        let (c, t) = self.properties();
        let expected = point(&target["centreMetres"])?;
        let inertia: [f64; 9] =
            serde_json::from_value(target["inertiaAboutCentreOfMassKgM2"].clone())?;
        require(
            (self.mass - num(&target["massKg"])?).abs() < 1e-7
                && c.iter()
                    .zip(expected)
                    .all(|(x, y)| (x - y).abs() <= 1e-10 * (1. + y.abs())),
            "independent centre",
        )?;
        require(
            t.iter()
                .zip(inertia)
                .all(|(x, y)| (x - y).abs() <= 1e-7 + 1e-10 * y.abs())
                && [inertia[1], inertia[2], inertia[5]] == [inertia[3], inertia[6], inertia[7]],
            "independent tensor",
        )
    }
}
fn multiply(rows: [Point; 3], v: Point) -> Point {
    rows.map(|r| dot(r, v))
}
pub(super) fn solve(rows: [Point; 3], v: Point) -> Result<Point> {
    let [a, b, c] = rows;
    let det = dot(a, cross(b, c));
    require(
        a[0] > 0. && a[0] * b[1] > a[1] * b[0] && det > 0.,
        "nonpositive inertia",
    )?;
    let adj = [cross(b, c), cross(c, a), cross(a, b)];
    Ok(from_fn(|i| dot(adj.map(|p| p[i]), v) / det))
}
pub(super) fn verify(old: &Value, record: &Value, detail: &Mesh) -> Result<()> {
    let mut raw = Moments::default();
    for row in array(&old["stockComponents"])? {
        let start = index(&row["faceStart"])?;
        let density = num(&row["stockKgPerSquareMetre"])?;
        for f in detail
            .triangles
            .get(start..start + index(&row["faceCount"])?)
            .ok_or("component range")?
        {
            let p = f.map(|i| detail.points[i]);
            let m = norm(cross(sub(p[1], p[0]), sub(p[2], p[0]))) * density / 6.;
            for k in 0..3 {
                raw.sample(
                    m,
                    from_fn(|i| (4. * p[k][i] + p[(k + 1) % 3][i] + p[(k + 2) % 3][i]) / 6.),
                )
            }
        }
    }
    require(
        (raw.mass - num(&old["stockMassKg"])?).abs() < 1e-7,
        "surface mass",
    )?;
    for part in array(&record["finiteIntrinsicHardware"])? {
        let m = num(&part["massKg"])?;
        let c = point(&part["centreMetres"])?;
        let d = point(&part["dimensionsMetres"])?;
        let mut single = Moments::default();
        single.solid(m, c, d);
        single.compare(part)?;
        raw.solid(m, c, d);
    }
    let reserve = num(&old["roundingReserveKg"])?;
    require(reserve >= 0., "negative reserve")?;
    raw.sample(reserve, raw.properties().0);
    let dry = &record["emptyDryReference"];
    raw.compare(dry)?;
    let (c, t) = raw.properties();
    let matrix = from_fn(|i| from_fn(|j| t[3 * i + j]));
    let lever = sub([4., 3., -10.], c);
    let impulse = [1200., -600., 900.];
    let angular = cross(lever, impulse);
    let w = solve(matrix, angular)?;
    let linear = impulse.map(|x| x / raw.mass);
    let energy = dot(impulse, linear) + dot(angular, w);
    let speed = cross(w, lever);
    require(
        norm(sub(multiply(matrix, w), angular)) < 1e-9
            && (energy - dot(impulse, from_fn(|i| linear[i] + speed[i]))).abs() < 2e-9
            && t.iter()
                .zip(array(&old["inertiaAboutCentreOfMassKgM2"])?)
                .any(|(&x, y)| {
                    y.as_f64()
                        .is_some_and(|y| (x - y).abs() > 1e-9 + 1e-12 * y.abs())
                }),
        "impulse or unchanged point inertia",
    )
}
