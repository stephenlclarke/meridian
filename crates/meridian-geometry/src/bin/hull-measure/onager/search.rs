pub(super) type V = [f64; 3];
pub(super) type Face = [V; 3];

pub(super) fn difference(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(super) fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn segment(p: V, a: V, b: V) -> f64 {
    let d = difference(b, a);
    let v = difference(p, a);
    let size = dot(d, d);
    let t = if size > 0.0 {
        (dot(d, v) / size).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let delta = difference(v, d.map(|x| x * t));
    dot(delta, delta)
}

pub(super) fn distance_squared(p: V, [a, b, c]: Face) -> f64 {
    let u = difference(b, a);
    let v = difference(c, a);
    let r = difference(p, a);
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let det = uu * vv - uv * uv;
    let x = vv * dot(u, r) - uv * dot(v, r);
    let y = uu * dot(v, r) - uv * dot(u, r);
    if det > 0.0 && x >= 0.0 && y >= 0.0 && x + y <= det {
        let delta = std::array::from_fn(|i| r[i] - (u[i] * x + v[i] * y) / det);
        dot(delta, delta)
    } else {
        segment(p, a, b).min(segment(p, b, c)).min(segment(p, c, a))
    }
}

pub struct Node {
    low: V,
    high: V,
    content: Contents,
}

enum Contents {
    Leaf(Vec<(usize, Face)>),
    Branch(Box<[Node; 2]>),
}

impl Node {
    pub(super) fn build(items: &mut [(usize, Face)]) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for (_, face) in items.iter() {
            for point in face {
                for i in 0..3 {
                    low[i] = low[i].min(point[i]);
                    high[i] = high[i].max(point[i]);
                }
            }
        }
        let content = if items.len() <= 6 {
            Contents::Leaf(items.to_vec())
        } else {
            let span = difference(high, low);
            let axis = (1..3).fold(0, |a, b| if span[b] > span[a] { b } else { a });
            let mid = items.len() / 2;
            let centre = |f: &Face| f[0][axis] + f[1][axis] + f[2][axis];
            items.select_nth_unstable_by(mid, |a, b| centre(&a.1).total_cmp(&centre(&b.1)));
            let (a, b) = items.split_at_mut(mid);
            Contents::Branch(Box::new([Self::build(a), Self::build(b)]))
        };
        Self { low, high, content }
    }

    fn lower(&self, p: V) -> f64 {
        let delta = std::array::from_fn(|i| (self.low[i] - p[i]).max(p[i] - self.high[i]).max(0.0));
        dot(delta, delta)
    }

    pub(super) fn hit(&self, p: V) -> (f64, usize) {
        let mut best = (f64::INFINITY, usize::MAX);
        self.nearest(p, &mut best);
        best
    }

    fn nearest(&self, p: V, best: &mut (f64, usize)) {
        match &self.content {
            Contents::Leaf(faces) => {
                for &(id, face) in faces {
                    let candidate = (distance_squared(p, face), id);
                    if candidate < *best {
                        *best = candidate;
                    }
                }
            }
            Contents::Branch(pair) => {
                let bounds = pair.each_ref().map(|node| node.lower(p));
                let first = usize::from(bounds[1] < bounds[0]);
                for i in [first, 1 - first] {
                    if bounds[i] <= best.0 {
                        pair[i].nearest(p, best);
                    }
                }
            }
        }
    }
}

pub(crate) fn add(a: V, b: V, t: f64) -> V {
    std::array::from_fn(|i| a[i] + t * b[i])
}
pub(crate) fn closest(p: V, [a, b, c]: [V; 3]) -> V {
    const EPS: f64 = 1e-13;
    let ab = difference(b, a);
    let ac = difference(c, a);
    let ap = difference(p, a);
    let (u, v) = (dot(ab, ap), dot(ac, ap));
    if u < EPS && v < EPS {
        return a;
    }
    let bp = difference(p, b);
    let (w, x) = (dot(ab, bp), dot(ac, bp));
    if w > -EPS && x <= w {
        return b;
    }
    let vc = u * x - w * v;
    if vc < EPS && u > -EPS && w < EPS {
        return add(a, ab, u / (u - w));
    }
    let cp = difference(p, c);
    let (y, z) = (dot(ab, cp), dot(ac, cp));
    if z > -EPS && y <= z {
        return c;
    }
    let vb = y * v - u * z;
    if vb < EPS && v > -EPS && z < EPS {
        return add(a, ac, v / (v - z));
    }
    let va = w * z - y * x;
    if va < EPS && x - w > -EPS && y - z > -EPS {
        return add(b, difference(c, b), (x - w) / ((x - w) + (y - z)));
    }
    let denom = 1.0 / (va + vb + vc);
    add(add(a, ab, vb * denom), ac, vc * denom)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_matches_exhaustive_search_including_ties_and_collapsed_faces() {
        let mut items: Vec<_> = (0..32)
            .map(|id| {
                let x = f64::from(id / 2);
                (
                    id as usize,
                    [[x, 0., 0.], [x, 1., 0.], [x, 0., f64::from(id % 3)]],
                )
            })
            .collect();
        let tree = Node::build(&mut items);
        for i in -30..120 {
            let p = [f64::from(i) / 5., f64::from(i % 5) / 4., 0.25];
            let mut best = (f64::INFINITY, usize::MAX);
            tree.nearest(p, &mut best);
            assert!(
                items
                    .iter()
                    .all(|&(id, face)| (distance_squared(p, face), id) >= best)
            );
        }
        assert_eq!(
            distance_squared([0.25, 0.25, 2.], [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]),
            4.
        );
        assert_eq!(segment([1., 0., 0.], [0.; 3], [0.; 3]), 1.);
    }
}
