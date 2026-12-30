//! Convert the original binary64 metre coordinates once, in Rust.
//! The binary input carries IEEE bits, indices and receipt labels only.
use super::{Index, Input, Point, Q, ResultOf, Triangle, Z, directed, join, surface};
use std::{array::from_fn, collections::BTreeSet};

type Vector = [f64; 3];

fn vector(input: &mut Input<'_>) -> ResultOf<Vector> {
    let p = input.triple::<u64>()?.map(f64::from_bits);
    if p.iter().all(|x| x.is_finite()) {
        Ok(p)
    } else {
        Err("non-finite vertex")
    }
}

pub(super) fn grid(v: Vector) -> ResultOf<Point> {
    let p = v.map(|x| (x * 1048576.).round_ties_even());
    if p.iter().any(|x| x.abs() >= i64::MAX as f64) {
        return Err("invalid grid coordinate");
    }
    Ok(p.map(|x| Z::from(x as i64)))
}

fn face(input: &mut Input<'_>) -> ResultOf<[Vector; 3]> {
    Ok([vector(input)?, vector(input)?, vector(input)?])
}
pub(super) fn quantise([a, b, c]: [Vector; 3]) -> ResultOf<Triangle> {
    Ok([grid(a)?, grid(b)?, grid(c)?])
}

pub(super) fn triangles(input: &mut Input<'_>) -> ResultOf<Vec<Triangle>> {
    input.list(|i| quantise(face(i)?))
}

pub(super) fn centroid([a, b, c]: [Vector; 3]) -> ResultOf<Point> {
    grid(from_fn(|k| (a[k] + b[k] + c[k]) / 3.))
}

pub(super) fn adaptive(index: &Index, input: &mut Input<'_>) -> ResultOf<String> {
    let minimum = input.read()?;
    let mut samples: BTreeSet<_> = input.list(|i| grid(vector(i)?))?.into_iter().collect();
    let add_vertices = samples.is_empty();
    let patches = input.list(|i| {
        let tri = face(i)?;
        samples.insert(centroid(tri)?);
        let patch = quantise(tri)?;
        if add_vertices {
            samples.extend(patch.iter().cloned());
        }
        Ok(patch)
    })?;
    let threshold = surface::threshold(index, samples.into_iter().collect(), minimum)?;
    Ok(surface::full_upper(index, patches, threshold).to_string())
}

pub(super) fn dyadic(vertices: Vec<Vector>, unit: f64, depth: usize) -> ResultOf<(Vec<Point>, Z)> {
    let mut scale = Z::from(1);
    let mut values = Vec::new();
    for v in vertices {
        for x in v {
            let q = Q::from_float(x * unit).ok_or("unrepresentable coordinate")?;
            if q.denom() > &scale {
                scale = q.denom().clone();
            }
            values.push(q);
        }
    }
    scale <<= depth;
    let points = values
        .as_chunks::<3>()
        .0
        .iter()
        .map(|v| from_fn(|i| v[i].numer() * (&scale / v[i].denom())))
        .collect();
    Ok((points, scale))
}

pub(super) fn fan(input: &mut Input<'_>) -> ResultOf<String> {
    let (points, scale) = dyadic(input.list(vector)?, 1., 0)?;
    surface::certify(&points, scale, &input.list(Input::triple)?)?;
    Ok(String::new())
}

pub(super) fn indexed(points: &[Point], ids: Vec<[usize; 3]>) -> ResultOf<Vec<Triangle>> {
    ids.into_iter()
        .map(|face| {
            if face.iter().any(|&i| i >= points.len()) {
                return Err("invalid mesh index");
            }
            Ok(face.map(|i| points[i].clone()))
        })
        .collect()
}

pub(super) fn report(input: &mut Input<'_>) -> ResultOf<String> {
    let unit = f64::from_bits(input.read()?);
    if !(unit > 0. && unit.is_finite()) {
        return Err("invalid source unit");
    }
    let mut vertices = input.list(vector)?;
    let split = vertices.len();
    vertices.extend(input.list(vector)?);
    let (vertices, scale) = dyadic(vertices, unit, 12)?;
    let source = indexed(&vertices[..split], input.list(Input::triple)?)?;
    let target = Index::new(indexed(&vertices[split..], input.list(Input::triple)?)?)?;
    let (w, cap, count) = directed::measure(&target, source, scale.clone())?;
    let metres = |n: Z| Q::new(n, scale.clone());
    let (squared, floor, ceil) = limits(w.best, cap, &scale);
    let triangle = &target.triangles[w.ties[0]];
    let mut bounds = Vec::new();
    for i in 0..3 {
        let mut axis = triangle.each_ref().map(|v| v[i].clone());
        axis.sort();
        let [lo, _, hi] = axis;
        bounds.extend([metres(lo), metres(hi)]);
    }
    Ok(format!(
        "{floor} {ceil} {count} {} {squared} {} {} {}",
        w.face,
        join(w.point.map(metres)),
        join(bounds),
        join(w.ties)
    ))
}

pub(super) fn limits(best: Q, cap: Q, scale: &Z) -> (Q, Z, Z) {
    let squared = best / scale.pow(2);
    let floor = (&squared * Z::from(1_000_000)).to_integer().sqrt();
    let upper = cap * Z::from(1_000_000) / scale.pow(2);
    let mut ceil = upper.to_integer().sqrt();
    if Q::from_integer(ceil.pow(2)) < upper {
        ceil += 1;
    }
    (squared, floor, ceil)
}
