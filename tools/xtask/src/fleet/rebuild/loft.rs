//! Select outward facets of the original point cloud. Only diagonal choices on
//! planar polygons and texture seams with multiple nearest faces are authored.
use super::*;
use crate::studio::surface::closest;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Selection {
    diagonals: BTreeSet<[usize; 2]>,
    ties: BTreeMap<usize, usize>,
    seams: Vec<[Face; 3]>,
}

type Triangle = [Point; 3];
pub(super) fn centroid([a, b, c]: Triangle) -> Point {
    std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.)
}
fn squared(a: Point, b: Point) -> f64 {
    let d = sub(a, b);
    dot(d, d)
}
fn span(points: &[Point]) -> f64 {
    (0..3)
        .map(|i| {
            let values = points.iter().map(|v| v[i]);
            values.clone().fold(f64::NEG_INFINITY, f64::max) - values.fold(f64::INFINITY, f64::min)
        })
        .fold(0., f64::max)
}
fn hull(points: &[Point], choices: &BTreeSet<[usize; 2]>) -> Result<Vec<Face>> {
    let n = points.len();
    let eps = span(points) * 1e-11;
    let mut faces = vec![];
    let mut used = BTreeSet::new();
    for i in 0..n {
        for j in i + 1..n {
            let a = points[i];
            let line = sub(points[j], a);
            'tri: for k in j + 1..n {
                let normal = cross(line, sub(points[k], a));
                let tol = norm(normal) * eps;
                if tol == 0. {
                    continue;
                }
                let mut sign = 0;
                let mut plane = vec![];
                for (idx, &p) in points.iter().enumerate() {
                    let d = dot(normal, sub(p, a));
                    if d.abs() <= tol {
                        plane.push(idx);
                        continue;
                    }
                    let current = if d > 0. { 1 } else { -1 };
                    if sign != 0 && sign != current {
                        continue 'tri;
                    }
                    sign = current;
                }
                if sign == 0 {
                    continue;
                }
                if plane.len() > 3 {
                    for [x, y] in [[i, j], [j, k], [i, k]] {
                        let edge = sub(points[y], points[x]);
                        let mut sides = [false; 2];
                        for &idx in &plane {
                            let d = dot(normal, cross(edge, sub(points[idx], points[x])));
                            if d.abs() > tol {
                                sides[usize::from(d > 0.)] = true
                            }
                        }
                        if sides == [true, true] {
                            if !choices.contains(&[x, y]) {
                                continue 'tri;
                            }
                            used.insert([x, y]);
                        }
                    }
                }
                faces.push(if sign < 0 { [i, j, k] } else { [i, k, j] });
            }
        }
    }
    if &used != choices {
        return Err("changed planar choices".into());
    }
    faces.sort_unstable();
    if Section::solid(points, &faces, 2)? <= 0. {
        return Err("reversed hull".into());
    }
    Ok(faces)
}

fn projection(p: Point, tri: Triangle) -> f64 {
    squared(p, closest(p, tri))
}
pub(super) fn select(tris: &[Triangle], ctr: Point, tie: Option<usize>) -> Result<usize> {
    let (i, d) = tris
        .iter()
        .enumerate()
        .map(|(i, &t)| (i, projection(ctr, t)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .ok_or("empty source")?;
    if let Some(k) = tie {
        let other = projection(ctr, *tris.get(k).ok_or("unknown surface")?);
        if (other - d).abs() >= 1e-8 {
            return Err("texture choice outside nearest source surface".into());
        }
        return Ok(k);
    }
    Ok(i)
}
fn seam(
    context: (&Section, &[usize], &[Face]),
    observe: &mut Observer<'_>,
    tris: &[Triangle],
    centres: &[Point],
    nearest: &mut [usize],
    [target, first, other]: [Face; 3],
) -> Result<()> {
    let (row, ids, patch) = context;
    let i = patch
        .iter()
        .position(|f| f.map(|k| ids[k]) == target)
        .ok_or("missing facet")?;
    let find = |face: Face| {
        row.faces
            .iter()
            .position(|f| *f == face)
            .ok_or("missing source face")
    };
    let (a, b) = (find(first)?, find(other)?);
    let mut point = centres[i];
    observe(i, [a, b], &mut nearest[i], &mut point, centroid(tris[a]));
    if ![a, b].contains(&nearest[i]) {
        return Err("unexpected source face".into());
    }
    let precision = [tris[a], tris[b]]
        .iter()
        .flatten()
        .flatten()
        .map(|x| x.abs())
        .fold(0., f64::max);
    let error = sub(closest(point, tris[a]), closest(point, tris[b]));
    if error
        .iter()
        .any(|d| d.abs() > precision.next_up() - precision)
    {
        return Err("projection off texture seam".into());
    }
    nearest[i] = a;
    Ok(())
}
fn restore_materials(
    row: &Section,
    tris: &[Triangle],
    centres: &[Point],
    nearest: &mut [usize],
) -> Result<()> {
    let materials = row
        .materials
        .iter()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    let all: BTreeSet<_> = materials.iter().copied().collect();
    let mut counts = BTreeMap::new();
    for &i in nearest.iter() {
        *counts.entry(materials[i]).or_insert(0usize) += 1;
    }
    for mat in all {
        if counts.get(&mat).copied().unwrap_or(0) > 0 {
            continue;
        }
        let mut best = (f64::INFINITY, 0, 0);
        for (i, &selected) in nearest.iter().enumerate() {
            if counts[&materials[selected]] <= 1 {
                continue;
            }
            for (j, &m) in materials.iter().enumerate() {
                if m != mat {
                    continue;
                }
                let dist = norm(sub(centres[i], centroid(tris[j])));
                if dist < best.0 {
                    best = (dist, i, j)
                }
            }
        }
        let (d, i, j) = best;
        if !d.is_finite() {
            return Err("no replacement for missing surface material".into());
        }
        *counts
            .get_mut(&materials[nearest[i]])
            .ok_or("unknown material")? -= 1;
        nearest[i] = j;
        counts.insert(mat, 1);
    }
    Ok(())
}
pub(super) fn texture(row: &Section, tri: Triangle, face: Triangle, i: usize) -> Value {
    let map = &row.maps[i];
    let uv = face.map(|p| {
        let mut k = 0;
        for j in 1..3 {
            if norm(sub(tri[j], p)) < norm(sub(tri[k], p)) {
                k = j;
            }
        }
        &map["uv"][k]
    });
    json!({"texture":map["texture"],"uv":uv})
}

type Choices = BTreeMap<String, Selection>;
pub(super) fn recipes() -> Result<Choices> {
    Ok(serde_json::from_str(include_str!("choices.json"))?)
}
pub(super) fn build(
    row: &Section,
    ids: &[usize],
    key: &str,
    i: usize,
    choices: &Choices,
    observe: &mut Observer<'_>,
) -> Result<Section> {
    let tag = format!("{key}.{i}");
    let default = Selection::default();
    let recipe = choices.get(&tag).unwrap_or(&default);
    let vertices = row.chosen(ids)?;
    let points = vertices.iter().map(point).collect::<Result<Vec<_>>>()?;
    let faces = hull(&points, &recipe.diagonals).map_err(|e| format!("{tag}: {e}"))?;
    let src = row.points()?;
    let tris = row
        .faces
        .iter()
        .map(|f| f.map(|k| src[k]))
        .collect::<Vec<_>>();
    let centres = faces
        .iter()
        .map(|f| centroid(f.map(|k| points[k])))
        .collect::<Vec<_>>();
    let mut nearest = centres
        .iter()
        .enumerate()
        .map(|(k, &p)| select(&tris, p, recipe.ties.get(&k).copied()))
        .collect::<Result<Vec<_>>>()?;
    for &pair in &recipe.seams {
        seam(
            (row, ids, &faces),
            observe,
            &tris,
            &centres,
            &mut nearest,
            pair,
        )?;
    }
    if key != "sh107" {
        restore_materials(row, &tris, &centres, &mut nearest)?;
    }
    let materials = nearest.iter().map(|&i| row.materials[i].clone()).collect();
    let maps = nearest
        .into_iter()
        .zip(&faces)
        .map(|(i, f)| texture(row, tris[i], f.map(|k| points[k]), i))
        .collect();
    Ok(Section {
        vertices,
        faces,
        materials,
        maps,
    })
}
