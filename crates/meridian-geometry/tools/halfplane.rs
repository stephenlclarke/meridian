//! Independent exact clipping. Never consumes the sweep's internal classification.
use num_traits::{Signed, Zero};
pub type Q = num_rational::BigRational;
pub type P = [Q; 2];
pub fn edges<T>(p: &[T]) -> impl Iterator<Item = (&T, &T)> {
    p.iter().zip(p.iter().cycle().skip(1))
}
pub fn cross(a: &P, b: &P, c: &P) -> Q {
    (&b[0] - &a[0]) * (&c[1] - &a[1]) - (&b[1] - &a[1]) * (&c[0] - &a[0])
}
pub fn area(p: &[P]) -> Q {
    edges(p).map(|(a, b)| &a[0] * &b[1] - &a[1] * &b[0]).sum()
}
pub fn interpolate<const N: usize>(p: &[Q; N], q: &[Q; N], t: &Q) -> [Q; N] {
    std::array::from_fn(|i| &p[i] + t * (&q[i] - &p[i]))
}
pub fn clip(poly: &[P], a: &P, b: &P) -> Vec<P> {
    let mut result = vec![];
    for (p, q) in edges(poly) {
        let x = cross(a, b, p);
        let y = cross(a, b, q);
        if !x.is_negative() {
            result.push(p.clone())
        }
        if (&x * &y).is_negative() {
            result.push(interpolate(p, q, &(&x / (&x - y))))
        }
    }
    result
}
pub fn intersection(p: &[P], q: &[P]) -> Q {
    let mut common = p.to_vec();
    for (a, b) in edges(q) {
        common = clip(&common, a, b);
        if common.len() < 3 {
            return Q::zero();
        }
    }
    area(&common)
}
