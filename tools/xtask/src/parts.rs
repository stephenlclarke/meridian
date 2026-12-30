//! Duplicate only the vertices shared by two independently moving supports.
use super::vectors::Point;
use std::collections::HashMap;
pub type Split = (Vec<Point>, Vec<[usize; 3]>);

pub fn explorer(points: &[Point], triangles: &[[usize; 3]], native: bool) -> Split {
    let (starts, stride, rings, cuts) = if native {
        ([(36, 64), (92, 160)], 4, 5, [1, 2, 3])
    } else {
        ([(388, 768), (1124, 2216)], 12, 28, [5, 14, 22])
    };
    let mut vertices = points.to_vec();
    let mut faces = triangles.to_vec();
    let mut groups = HashMap::new();
    let mut duplicates = HashMap::new();
    for (vertex, face) in starts {
        for triangle in &mut faces[face..face + 2 * rings * stride - 4] {
            let ring = (triangle.iter().copied().min().unwrap_or(vertex) - vertex) / stride;
            let band = cuts.partition_point(|&cut| cut <= ring);
            for i in triangle {
                if *groups.entry(*i).or_insert(band) != band {
                    *i = *duplicates.entry((*i, band)).or_insert_with(|| {
                        vertices.push(points[*i]);
                        vertices.len() - 1
                    });
                }
            }
        }
    }
    (vertices, faces)
}

pub fn lanner(points: &[Point], triangles: &[[usize; 3]], candidate: bool) -> Split {
    let (n, stride) = if candidate { (52, 4) } else { (540, 12) };
    let last = n / stride - 1;
    let mut vertices = Vec::new();
    let mut indices = HashMap::new();
    let faces = triangles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let sector = if i >= 2 * n - 4 {
                12
            } else {
                let [a, b, c] = t.map(|k| k / stride);
                let ring = a.min(b).min(c);
                if a == b && b == c {
                    if a == 0 { 0 } else { 11 }
                } else {
                    (2 * ring + 1) * 6 / last
                }
            };
            t.map(|k| {
                *indices.entry((sector, k)).or_insert_with(|| {
                    vertices.push(points[k]);
                    vertices.len() - 1
                })
            })
        })
        .collect();
    (vertices, faces)
}
