use super::*;
pub type Point = [f64; 3];
pub fn point(v: &Value) -> Result<Point> {
    if array(v)?.len() != 3 {
        return Err("expected triple".into());
    }
    Ok([num(&v[0])?, num(&v[1])?, num(&v[2])?])
}
pub fn face(v: &Value, n: usize) -> Result<[usize; 3]> {
    if array(v)?.len() != 3 {
        return Err("expected triangle".into());
    }
    let ids = [index(&v[0])?, index(&v[1])?, index(&v[2])?];
    if ids.iter().any(|&i| i >= n) {
        return Err("invalid triangle index".into());
    }
    Ok(ids)
}
pub fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
pub fn cross([x, y, z]: Point, [u, v, w]: Point) -> Point {
    [y * w - z * v, z * u - x * w, x * v - y * u]
}
pub fn dot(a: Point, b: Point) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
pub fn norm(a: Point) -> f64 {
    dot(a, a).sqrt()
}
