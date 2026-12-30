use super::search::difference as sub;
pub(crate) use super::search::{add, closest};
use super::*;
pub(super) struct Sample {
    pub point: V,
    pub face: Face,
    pub weights: [i64; 3],
}
pub(super) fn exposed(pieces: &[Piece], slot: usize) -> Vec<Sample> {
    let mut samples = vec![];
    let lattice = [[4., 0., 0.], [0., 4., 0.], [0., 0., 4.]];
    let centroid = |[a, b, c]: Face| -> V { from_fn(|i| (a[i] + b[i] + c[i]) / 3.) };
    let mut emit = |face, normal, base, weights| {
        let point = add(base, normal, RADIUS);
        if pieces.iter().enumerate().all(|(k, q)| {
            k == slot
                || (0..3).any(|i| {
                    point[i] < q.lower[i] - RADIUS - 1e-8 || point[i] > q.higher[i] + RADIUS + 1e-8
                })
                || q.planes
                    .iter()
                    .any(|&(n, h)| dot(n, point) > h + RADIUS + 1e-8)
        }) {
            samples.push(Sample {
                point,
                face,
                weights,
            });
        }
    };
    for outer in 0..4 {
        for inner in 0..4 {
            let tri = split(split(lattice)[inner])[outer];
            let weights = from_fn(|i| (tri[0][i] + tri[1][i] + tri[2][i]) as i64);
            for &(face, normal) in &pieces[slot].supports {
                emit(
                    face,
                    normal,
                    centroid(split(split(face)[inner])[outer]),
                    weights,
                );
            }
        }
    }
    for &(face, normal) in &pieces[slot].supports {
        for (i, &p) in face.iter().enumerate() {
            emit(face, normal, p, from_fn(|j| if i == j { 12 } else { 0 }))
        }
    }
    samples
}
impl Sample {
    pub(super) fn certify(
        &self,
        pieces: &[Piece],
        slot: usize,
        faces: &[crate::Triangle],
        lower: i64,
    ) -> ResultOf<()> {
        let [a, b, c] = self.face.map(exact);
        let n = mesh::cross(&mesh::sub(&b, &a), &mesh::sub(&c, &a));
        let grid = Z::from(1) << 20usize;
        let root = (mesh::dot(&n, &n) * grid.pow(2)).sqrt();
        let reported = exact(self.point);
        if self.weights.iter().sum::<i64>() != 12
            || self.weights.iter().any(|&x| x < 0)
            || root == Z::from(0)
        {
            return Err("invalid barycentric witness".into());
        }
        for i in 0..3 {
            let base = Q::new(
                &a[i] * self.weights[0] + &b[i] * self.weights[1] + &c[i] * self.weights[2],
                12 * scale(),
            );
            for length in [root.clone(), &root + 1] {
                let offset = Q::new(&n[i] * &grid, length * 50);
                let error = Q::new(reported[i].clone(), scale()) - &base - offset;
                if error.numer().magnitude() * 2_000_000u32 >= *error.denom().magnitude() {
                    return Err("sample outside support interval".into());
                }
            }
        }
        if !clear_of_other_pieces(pieces, slot, &reported) {
            return Err("exposed sample is occluded".into());
        }
        surface::verify_lower(&reported, scale() / 1000, (lower * 1000 + 1).into(), faces)?;
        Ok(())
    }
}

pub(super) fn cross_source(tree: &Node, faces: &[Face], points: &[V]) -> ResultOf<(usize, f64)> {
    let mut best = None;
    for (i, &p) in points.iter().enumerate() {
        let (distance, k) = tree.hit(p);
        let residual = sub(p, closest(p, faces[k]));
        let rank = (distance, dot(residual, residual));
        if best.is_none_or(|(_, prev)| rank > prev) {
            best = Some((i, rank))
        }
    }
    best.map(|(i, (d, _))| (i, d.sqrt()))
        .ok_or("empty opposite mesh".into())
}
