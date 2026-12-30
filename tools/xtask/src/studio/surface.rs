//! Display only. Collision and clearance are always decided by meridian-hull-tool.
use crate::{vectors::*, *};
use serde_json::json;
use std::{collections::BTreeMap, fs};
const EPS: f64 = 1e-10;
type Tri = [usize; 3];
type Surface = (Vec<Point>, Vec<Tri>);
fn add(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|i| a[i] + t * b[i])
}
fn farthest(p: &[Point], f: impl Fn(Point) -> f64) -> usize {
    (1..p.len()).fold(0, |a, b| if f(p[b]) > f(p[a]) { b } else { a })
}
pub(crate) fn hull(p: &[Point]) -> Result<Vec<Tri>> {
    let b = farthest(p, |q| norm(sub(q, p[0])));
    let line = sub(p[b], p[0]);
    let c = farthest(p, |q| norm(cross(line, sub(q, p[0]))));
    let normal = cross(line, sub(p[c], p[0]));
    let d = farthest(p, |q| dot(normal, sub(q, p[0])).abs());
    if norm(line) <= EPS
        || norm(normal) <= EPS * norm(line)
        || dot(normal, sub(p[d], p[0])).abs() <= EPS * norm(normal)
    {
        return Err("Sampled envelope has no three-dimensional extent".into());
    }
    let seed = [0, b, c, d];
    let center = std::array::from_fn(|i| seed.iter().map(|&j| p[j][i]).sum::<f64>() / 4.);
    let orient = |[i, j, k]: Tri| -> Result<(Tri, Point)> {
        let n = cross(sub(p[j], p[i]), sub(p[k], p[i]));
        let len = norm(n);
        if len <= EPS * EPS {
            return Err("Degenerate sampled envelope face".into());
        }
        if dot(n, sub(center, p[i])) > 0. {
            Ok(([i, k, j], n.map(|x| -x / len)))
        } else {
            Ok(([i, j, k], n.map(|x| x / len)))
        }
    };
    let mut faces = [[0, b, c], [0, b, d], [0, c, d], [b, c, d]]
        .map(orient)
        .into_iter()
        .collect::<Result<Vec<_>>>()?;
    for (i, &point) in p.iter().enumerate() {
        if seed.contains(&i) {
            continue;
        }
        let mut edges = Vec::new();
        faces.retain(|&([a, b, c], n)| {
            if dot(n, sub(point, p[a])) <= EPS {
                return true;
            }
            for (u, v) in [(a, b), (b, c), (c, a)] {
                if let Some(j) = edges.iter().position(|&pair| pair == (v, u)) {
                    edges.remove(j);
                } else {
                    edges.push((u, v));
                }
            }
            false
        });
        for (u, v) in edges {
            faces.push(orient([u, v, i])?)
        }
    }
    Ok(faces.into_iter().map(|(t, _)| t).collect())
}

fn sample(group: &[Point], radius: f64) -> Result<Surface> {
    let &origin = group.first().ok_or("empty group")?;
    let size = group
        .iter()
        .map(|&p| norm(sub(p, origin)))
        .fold(radius, f64::max);
    if !size.is_finite() || size <= 0. {
        return Err("invalid group extent".into());
    }
    let local: Vec<_> = group
        .iter()
        .map(|&p| sub(p, origin).map(|x| x / size))
        .collect();
    let mut cloud = Vec::new();
    for x in -6_i32..=6 {
        for y in -6_i32..=6 {
            for z in -6_i32..=6 {
                if x.abs() + y.abs() + z.abs() != 6 {
                    continue;
                }
                let v = [x, y, z].map(f64::from);
                let d = v.map(|t| t / norm(v));
                let support = local[farthest(&local, |q| dot(q, d))];
                cloud.push(add(support, d, radius / size));
            }
        }
    }
    cloud.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    cloud.dedup();
    let mut faces = hull(&cloud)?;
    let mut used = vec![false; cloud.len()];
    for &i in faces.iter().flatten() {
        used[i] = true;
    }
    let mut new = vec![0; cloud.len()];
    let mut vertices = Vec::new();
    for (i, p) in cloud.into_iter().enumerate() {
        if !used[i] {
            continue;
        }
        let v = add(origin, p, size);
        if v.iter().any(|x| !x.is_finite()) || vertices.contains(&v) {
            return Err("unrepresentable point".into());
        }
        new[i] = vertices.len();
        vertices.push(v);
    }
    for i in faces.iter_mut().flatten() {
        *i = new[*i]
    }
    Ok((vertices, faces))
}

pub(crate) fn closest(p: Point, [a, b, c]: [Point; 3]) -> Point {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let (u, v) = (dot(ab, ap), dot(ac, ap));
    if u <= 0. && v <= 0. {
        return a;
    }
    let bp = sub(p, b);
    let (w, x) = (dot(ab, bp), dot(ac, bp));
    if w >= 0. && x <= w {
        return b;
    }
    let vc = u * x - w * v;
    if vc <= 0. && u >= 0. && w <= 0. {
        return add(a, ab, u / (u - w));
    }
    let cp = sub(p, c);
    let (y, z) = (dot(ab, cp), dot(ac, cp));
    if z >= 0. && y <= z {
        return c;
    }
    let vb = y * v - u * z;
    if vb <= 0. && v >= 0. && z <= 0. {
        return add(a, ac, v / (v - z));
    }
    let va = w * z - y * x;
    if va <= 0. && x >= w && y >= z {
        return add(b, sub(c, b), (x - w) / (x - w + y - z));
    }
    let denom = va + vb + vc;
    add(add(a, ab, vb / denom), ac, vc / denom)
}

fn fit(v: &Value, original: &Value, points: &[Point], faces: &[Tri]) -> Result<Value> {
    if ["detail", "native", "metresPerUnit", "roundingMetres"]
        .iter()
        .all(|&k| v[k] == original[k])
    {
        let raw = fs::read(
            super::package::data().join("integration/sh023-peregrine-mk3/SURFACE-FIT.json"),
        )?;
        let summary = &serde_json::from_slice::<Value>(&raw)?["summary"]["detailed"];
        let sample = &summary["largestSample"];
        return Ok(
            json!({"maxMetres":sample["metres"],"point":sample["point"],"nearestPoint":sample["closestPoint"],"upperBoundMetres":num(&summary["fullUpperMillimetres"])?/1000.,"method":"Verified Peregrine exposed-surface sample; detailed mesh"}),
        );
    }
    let scale = num(&v["metresPerUnit"])?;
    let vertices = array(&v["detail"]["vertices"])?
        .iter()
        .map(|p| Ok(point(p)?.map(|x| x * scale)))
        .collect::<Result<Vec<_>>>()?;
    let mesh = array(&v["detail"]["triangles"])?
        .iter()
        .map(|f| Ok(face(f, vertices.len())?.map(|i| vertices[i])))
        .collect::<Result<Vec<_>>>()?;
    let mut count = 0;
    let mut worst = (-1., [0.; 3], [0.; 3]);
    let centres = faces
        .iter()
        .step_by(faces.len().div_ceil(256).max(1))
        .map(|f| std::array::from_fn(|i| f.iter().map(|&j| points[j][i]).sum::<f64>() / 3.));
    for p in centres.chain(
        points
            .iter()
            .copied()
            .step_by(points.len().div_ceil(256).max(1)),
    ) {
        count += 1;
        let mut best = (f64::INFINITY, [0.; 3]);
        for &f in &mesh {
            let q = closest(p, f);
            let d = sub(q, p);
            let sq = dot(d, d);
            if sq < best.0 {
                best = (sq, q)
            }
        }
        if best.0 > worst.0 {
            worst = (best.0, p, best.1)
        }
    }
    if !worst.0.is_finite() || count == 0 {
        return Err("no finite surface".into());
    }
    Ok(
        json!({"maxMetres":worst.0.sqrt(),"point":worst.1,"nearestPoint":worst.2,"samples":count,"method":"Sampled display piece surfaces to detailed mesh, including overlaps; no global bound"}),
    )
}
pub fn inspect(v: &Value, original: &Value, report: &mut Value) -> Result<()> {
    let mut groups = BTreeMap::<usize, Vec<Point>>::new();
    let scale = num(&v["metresPerUnit"])?;
    let r = num(&v["roundingMetres"])?;
    if scale <= 0. || r < 0. {
        return Err("invalid hull scale or rounding".into());
    }
    for key in ["detail", "native"] {
        let m = &v[key];
        let vertices = array(&m["vertices"])?;
        let labels = array(&m["groups"])?;
        if vertices.len() != labels.len() {
            return Err("invalid membership".into());
        }
        for (p, g) in vertices.iter().zip(labels) {
            groups
                .entry(index(g)?)
                .or_default()
                .push(point(p)?.map(|x| x * scale))
        }
    }
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    if groups.is_empty() {
        return Err("no support groups".into());
    }
    for group in groups.values_mut() {
        group.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let (points, local) = sample(group, r)?;
        faces.extend(local.into_iter().map(|t| t.map(|i| i + vertices.len())));
        vertices.extend(points);
    }
    report["fit"] = fit(v, original, &vertices, &faces)?;
    report["envelope"] = json!({"vertices":vertices,"triangles":faces});
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rounded_point_and_flat_group() -> Result<()> {
        let (cloud, faces) = sample(&[[1., 2., 3.]], 0.5)?;
        assert_eq!((cloud.len(), faces.len()), (146, 288));
        for f in faces {
            let [a, b, c] = f.map(|i| cloud[i]);
            assert!(dot(cross(sub(b, a), sub(c, a)), sub(a, [1., 2., 3.])) > 0.)
        }
        assert!(sample(&[[0.; 3], [1.; 3]], 0.).is_err());
        Ok(())
    }
    #[test]
    fn nearest_regions() {
        let tri = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
        for (q, w) in [
            ([-1., -1., 0.], tri[0]),
            ([2., 0., 0.], tri[1]),
            ([0., 2., 0.], tri[2]),
            ([0.25, 0.25, 1.], [0.25, 0.25, 0.]),
            ([1., 1., 0.], [0.5, 0.5, 0.]),
        ] {
            assert_eq!(closest(q, tri), w)
        }
    }
}
#[cfg(test)]
mod contracts {
    use super::*;
    fn closed(group: &[Point], radius: f64) -> Result<Vec<Point>> {
        let (points, faces) = sample(group, radius)?;
        let mut edges = BTreeMap::new();
        for [a, b, c] in &faces {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                assert_ne!(i, j);
                assert!(edges.insert((*i, *j), true).is_none());
            }
        }
        assert!(edges.keys().all(|&(a, b)| edges.contains_key(&(b, a))));
        assert_eq!(points.len(), faces.len() / 2 + 2);
        Ok(points)
    }
    #[test]
    fn analytic_surfaces() -> Result<()> {
        for p in closed(&[[2., 3., 4.]], 1.3)? {
            assert!((norm(sub(p, [2., 3., 4.])) - 1.3).abs() < 1e-10);
        }
        for p in closed(&[[-6., 0., 0.], [6., 0., 0.]], 0.5)? {
            assert!((norm(sub(p, [p[0].clamp(-6., 6.), 0., 0.])) - 0.5).abs() < 1e-10);
        }
        let corners: Vec<_> = (0..8)
            .map(|i| std::array::from_fn(|j| if i & (1 << j) == 0 { -2. } else { 2. }))
            .collect();
        for p in closed(&corners, 0.25)? {
            assert!((norm(p.map(|x| (x.abs() - 2.).max(0.))) - 0.25).abs() < 1e-10);
        }
        let tetra = [[0.; 3], [1., 0., 0.], [0., 2., 0.], [0., 0., 3.]];
        let points = closed(&tetra, 0.)?;
        assert!(tetra.iter().all(|p| points.contains(p)));
        assert!(sample(&tetra[..3], 0.).is_err());
        closed(&tetra[..3], 0.1)?;
        Ok(())
    }
    #[test]
    fn seeded_groups() -> Result<()> {
        let mut seed = 1024u64;
        for n in [1, 2, 3, 4, 8, 20, 100] {
            for r in [0.02, 0.2, 2.] {
                let p: Vec<_> = (0..n)
                    .map(|_| {
                        std::array::from_fn(|_| {
                            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                            seed as f64 / (u64::MAX as f64) * 100. - 50.
                        })
                    })
                    .collect();
                closed(&p, r)?;
            }
        }
        Ok(())
    }
    #[test]
    fn disjoint_scaled_and_invalid() -> Result<()> {
        let mut v = serde_json::from_slice::<Value>(include_bytes!("twin-tetra.json"))?;
        for k in ["detail", "native"] {
            v[k]["groups"] = json!([1, 1, 1, 1, 2, 2, 2, 2]);
        }
        let inspect_one = |v: &Value| -> Result<Value> {
            let mut r = json!({});
            inspect(v, &Value::Null, &mut r)?;
            Ok(r["envelope"].take())
        };
        let view = inspect_one(&v)?;
        for tri in array(&view["triangles"])? {
            let ids = face(tri, array(&view["vertices"])?.len())?;
            let signs = ids.map(|i| view["vertices"][i][0].as_f64().is_some_and(|x| x < 0.));
            assert!(signs.iter().all(|x| *x == signs[0]));
        }
        for k in ["detail", "native"] {
            for name in ["groups", "vertices"] {
                v[k][name].as_array_mut().ok_or("mesh")?.reverse();
            }
        }
        assert_eq!(inspect_one(&v)?, view);
        for (k, x) in [("metresPerUnit", 0), ("roundingMetres", -1)] {
            let mut bad = v.clone();
            bad[k] = x.into();
            assert!(inspect_one(&bad).is_err());
        }
        for x in [json!(true), json!(-1)] {
            let mut bad = v.clone();
            bad["detail"]["groups"][0] = x;
            assert!(inspect_one(&bad).is_err());
        }
        let mut bad = v;
        bad["metresPerUnit"] = 2.into();
        bad["detail"]["vertices"][0][0] = json!(1e308);
        assert!(inspect_one(&bad).is_err());
        let v = json!({"metresPerUnit":4,"detail":{"vertices":[[0,0,0],[1,0,0],[0,1,0]],"triangles":[[0,1,2]]}});
        let report = fit(
            &v,
            &Value::Null,
            &[[1., 1., 1.], [1., 2., 1.], [2., 1., 1.]],
            &[[0, 1, 2]],
        )?;
        assert_eq!(report["maxMetres"], 1.);
        assert_eq!(report["nearestPoint"][2], 0.);
        Ok(())
    }
}
