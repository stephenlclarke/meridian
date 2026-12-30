//! Exact grid and dyadic coordinates. Do not round distances or discard equal faces.
use num_bigint::BigInt as Z;
use num_traits::Zero;
use std::array::from_fn;
use std::cmp::Ordering;

pub type Point = [Z; 3];
pub type Triangle = [Point; 3];

pub fn sub(a: &Point, b: &Point) -> Point {
    from_fn(|i| &a[i] - &b[i])
}
pub fn dot(a: &Point, b: &Point) -> Z {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}
pub fn cross(a: &Point, b: &Point) -> Point {
    from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        &a[j] * &b[k] - &a[k] * &b[j]
    })
}

// Keep the original numerator and denominator for the selected face.
// Avoiding a GCD on every distance also keeps tree traversal cheap.
#[derive(Debug)]
pub struct Distance(pub Z, pub Z);

impl Distance {
    pub fn compare(&self, other: &Self) -> Ordering {
        (&self.0 * &other.1).cmp(&(&other.0 * &self.1))
    }
    pub fn ceil(&self) -> Z {
        (&self.0 + &self.1 - 1) / &self.1
    }
}
fn segment(p: &Point, a: &Point, b: &Point) -> Distance {
    let ray = sub(b, a);
    let offset = sub(p, a);
    let advance = dot(&ray, &offset);
    if advance <= Z::zero() {
        return Distance(dot(&offset, &offset), 1.into());
    }
    let length = dot(&ray, &ray);
    if advance >= length {
        let delta = sub(p, b);
        return Distance(dot(&delta, &delta), 1.into());
    }
    Distance(
        dot(&offset, &offset) * &length - &advance * &advance,
        length,
    )
}
pub fn distance(p: &Point, [a, b, c]: &Triangle) -> Distance {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (aa, bb, cc) = (dot(&ab, &ab), dot(&ab, &ac), dot(&ac, &ac));
    let (pa, pc) = (dot(&ap, &ab), dot(&ap, &ac));
    let denom = &aa * &cc - &bb * &bb;
    let u = &cc * &pa - &bb * &pc;
    let v = &aa * &pc - &bb * &pa;
    if denom > Z::zero() && u >= Z::zero() && v >= Z::zero() && u + v <= denom {
        let h = dot(&ap, &cross(&ab, &ac));
        return Distance(&h * &h, denom);
    }
    let mut best = segment(p, a, b);
    for candidate in [segment(p, b, c), segment(p, c, a)] {
        if candidate.compare(&best).is_lt() {
            best = candidate
        }
    }
    best
}

struct Bounds {
    lo: Point,
    hi: Point,
}
impl Bounds {
    fn from_points(points: &Triangle) -> Self {
        let mut result = Self {
            lo: points[0].clone(),
            hi: points[0].clone(),
        };
        for p in &points[1..] {
            result.extend(p, p);
        }
        result
    }
    fn extend(&mut self, lo: &Point, hi: &Point) {
        for i in 0..3 {
            if lo[i] < self.lo[i] {
                self.lo[i] = lo[i].clone()
            }
            if hi[i] > self.hi[i] {
                self.hi[i] = hi[i].clone()
            }
        }
    }
    fn lower(&self, p: &Point) -> Z {
        let mut sum = Z::zero();
        for (i, value) in p.iter().enumerate() {
            let d = if value < &self.lo[i] {
                &self.lo[i] - value
            } else if value > &self.hi[i] {
                value - &self.hi[i]
            } else {
                continue;
            };
            sum += &d * &d;
        }
        sum
    }
}
struct Node {
    bounds: Bounds,
    children: Children,
}
enum Children {
    Leaf(Vec<usize>),
    Branch(Box<[Node; 2]>),
}
impl Node {
    fn build(ids: &mut [usize], boxes: &[Bounds]) -> Self {
        let first = &boxes[ids[0]];
        let mut bounds = Bounds {
            lo: first.lo.clone(),
            hi: first.hi.clone(),
        };
        for &id in ids.iter().skip(1) {
            bounds.extend(&boxes[id].lo, &boxes[id].hi);
        }
        let children = if ids.len() <= 8 {
            Children::Leaf(ids.to_vec())
        } else {
            // Resolve equal extents in XYZ order and equal box centres by source ID.
            let spread = sub(&bounds.hi, &bounds.lo);
            let mut axis = 0;
            for i in 1..3 {
                if spread[i] > spread[axis] {
                    axis = i
                }
            }
            ids.sort_by_cached_key(|&i| (&boxes[i].lo[axis] + &boxes[i].hi[axis], i));
            let (left, right) = ids.split_at_mut(ids.len() / 2);
            Children::Branch(Box::new([
                Self::build(left, boxes),
                Self::build(right, boxes),
            ]))
        };
        Self { bounds, children }
    }
    fn visit(&self, triangles: &[Triangle], p: &Point, best: &mut Option<Hit>) {
        match &self.children {
            Children::Leaf(ids) => {
                for &id in ids {
                    let d = distance(p, &triangles[id]);
                    match best {
                        Some(hit) => match d.compare(&hit.distance) {
                            Ordering::Less => {
                                hit.distance = d;
                                hit.faces.clear();
                                hit.faces.push(id);
                            }
                            Ordering::Equal => hit.faces.push(id),
                            Ordering::Greater => {}
                        },
                        None => {
                            *best = Some(Hit {
                                distance: d,
                                faces: vec![id],
                            })
                        }
                    }
                }
            }
            Children::Branch(nodes) => {
                let lower = nodes.each_ref().map(|node| node.bounds.lower(p));
                let near = usize::from(lower[1] < lower[0]);
                for id in [near, 1 - near] {
                    if best
                        .as_ref()
                        .is_none_or(|h| &lower[id] * &h.distance.1 <= h.distance.0)
                    {
                        nodes[id].visit(triangles, p, best);
                    }
                }
            }
        }
    }
}
pub struct Hit {
    pub distance: Distance,
    pub faces: Vec<usize>,
}
pub struct Index {
    pub triangles: Vec<Triangle>,
    root: Node,
}
impl Index {
    pub fn new(triangles: Vec<Triangle>) -> Result<Self, &'static str> {
        if triangles.is_empty() {
            return Err("empty mesh");
        }
        let boxes: Vec<_> = triangles.iter().map(Bounds::from_points).collect();
        let root = Node::build(&mut (0..triangles.len()).collect::<Vec<_>>(), &boxes);
        Ok(Self { triangles, root })
    }
    pub fn nearest(&self, point: &Point) -> Hit {
        let mut best = None;
        self.root.visit(&self.triangles, point, &mut best);
        let Some(mut hit) = best else {
            unreachable!("nonempty mesh always has a first leaf")
        };
        hit.faces.sort_unstable();
        hit
    }
}
