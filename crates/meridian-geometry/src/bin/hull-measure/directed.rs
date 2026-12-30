//! Directed Hausdorff bounds. Equal caps are refined in insertion order, and
//! the first point attaining a maximum remains the witness in the receipt.
use crate::mesh::{Index, Point, Triangle, distance};
use crate::surface::{centre, subdivide};
use num_bigint::BigInt as Z;
use num_rational::BigRational as Q;
use num_traits::Zero;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

#[derive(Eq, PartialEq, PartialOrd, Ord)]
struct Patch {
    cap: Q,
    order: Reverse<usize>,
    face: usize,
    depth: u8,
    vertices: Triangle,
}
pub struct Witness {
    pub best: Q,
    pub point: Point,
    pub face: usize,
    pub ties: Vec<usize>,
}
struct Search<'a> {
    mesh: &'a Index,
    cache: HashMap<Point, (Q, Vec<usize>)>,
    queue: BinaryHeap<Patch>,
    serial: usize,
    witness: Option<Witness>,
}
impl Search<'_> {
    fn visit(&mut self, point: &Point, face: usize) {
        if self.cache.len() >= 100_000 {
            self.cache.clear();
        }
        let (value, ties) = self.cache.entry(point.clone()).or_insert_with(|| {
            let hit = self.mesh.nearest(point);
            (Q::new(hit.distance.0, hit.distance.1), hit.faces)
        });
        if self.witness.as_ref().is_none_or(|w| w.best < *value) {
            self.witness = Some(Witness {
                best: value.clone(),
                point: point.clone(),
                face,
                ties: ties.clone(),
            })
        }
    }

    fn examine(&mut self, vertices: Triangle, face: usize, depth: u8) {
        for point in &vertices {
            self.visit(point, face)
        }
        let hit = self.mesh.nearest(&centre(&vertices));
        let reference = &self.mesh.triangles[hit.faces[0]];
        let cap = vertices
            .iter()
            .map(|p| {
                let d = distance(p, reference);
                Q::new(d.0, d.1)
            })
            .max()
            .unwrap_or_default();
        self.serial += 1;
        self.queue.push(Patch {
            cap,
            order: Reverse(self.serial),
            face,
            depth,
            vertices,
        });
    }
}
pub fn measure(
    mesh: &Index,
    source: Vec<Triangle>,
    scale: Z,
) -> Result<(Witness, Q, usize), &'static str> {
    if scale <= Z::zero() {
        return Err("invalid lattice scale");
    }
    let mut search = Search {
        mesh,
        cache: HashMap::new(),
        queue: BinaryHeap::new(),
        serial: 0,
        witness: None,
    };
    for (face, triangle) in source.into_iter().enumerate() {
        search.examine(triangle, face, 0)
    }
    let tolerance = Q::new(scale * 25, 1000.into());
    let mut refined = 0;
    while let Some(patch) = search.queue.pop() {
        let best = &search.witness.as_ref().ok_or("missing witness")?.best;
        let limit = Q::from_integer(best.to_integer().sqrt()) + &tolerance;
        if patch.cap <= &limit * &limit {
            return Ok((search.witness.ok_or("missing witness")?, patch.cap, refined));
        }
        if patch.depth >= 12 {
            return Err("directed fit exceeds subdivision limit");
        }
        for child in subdivide(patch.vertices) {
            search.examine(child, patch.face, patch.depth + 1)
        }
        refined += 1;
    }
    Err("empty directed source")
}
