use super::*;
fn clip_line([p, q]: &Edge, cell: &[P]) -> Option<Edge> {
    let (mut lo, mut hi) = (Q::zero(), Q::one());
    for (a, b) in edges(cell) {
        let x = cross(a, b, p);
        let y = cross(a, b, q);
        if x.is_negative() && y.is_negative() {
            return None;
        }
        if x.is_negative() {
            lo = lo.max(&x / (&x - y))
        } else if y.is_negative() {
            hi = hi.min(&x / (&x - y))
        }
    }
    (lo <= hi).then(|| [interpolate(p, q, &lo), interpolate(p, q, &hi)])
}
pub(super) fn source(
    f: &Face,
    all: &BTreeMap<Key, Face>,
    domain: &[P],
    k: usize,
) -> BTreeSet<Edge> {
    let mut lines = BTreeSet::new();
    let mut add = |a: &V, b: &V| {
        if let Some(mut line) = clip_line(&[project(a, k), project(b, k)], domain) {
            line.sort();
            lines.insert(line);
        }
    };
    let n = normal(&f.xyz);
    for other in all.values() {
        let v = &other.xyz;
        let d = v.each_ref().map(|p| dot(&n, &sub(p, &f.xyz[0])));
        if d.iter().all(Q::is_zero) {
            for (a, b) in edges(v) {
                add(a, b)
            }
            continue;
        }
        let mut hits = BTreeSet::new();
        for i in 0..3 {
            let j = (i + 1) % 3;
            if d[i].is_zero() {
                hits.insert(v[i].clone());
            }
            if (&d[i] * &d[j]).is_negative() {
                hits.insert(interpolate(&v[i], &v[j], &(&d[i] / (&d[i] - &d[j]))));
            }
        }
        if let (Some(a), Some(b)) = (hits.first(), hits.last()) {
            add(a, b)
        }
    }
    lines
}
pub(super) fn contacts(lines: &BTreeSet<Edge>) -> BTreeSet<P> {
    let mut set = lines.iter().flatten().cloned().collect::<BTreeSet<_>>();
    for (i, [a, b]) in lines.iter().enumerate() {
        for [c, d] in lines.iter().take(i) {
            let x = cross(c, d, a);
            let y = cross(c, d, b);
            if x != y
                && !(&x * &y).is_positive()
                && !(cross(a, b, c) * cross(a, b, d)).is_positive()
            {
                set.insert(interpolate(a, b, &(&x / (&x - y))));
            }
        }
    }
    set
}
pub(super) fn covered(
    cells: &[Vec<P>],
    tris: &[[P; 3]],
    protected: &BTreeSet<P>,
    lines: &BTreeSet<Edge>,
) -> Result<()> {
    let vertices = tris.iter().flatten().collect::<BTreeSet<_>>();
    for cell in cells {
        for p in protected {
            if edges(cell).all(|(a, b)| !cross(a, b, p).is_negative()) {
                ensure(vertices.contains(p), "lost protected point")?
            }
        }
        for line in lines {
            let Some([a, b]) = clip_line(line, cell) else {
                continue;
            };
            if a == b {
                ensure(vertices.contains(&a), "lost isolated point")?;
                continue;
            }
            let k = usize::from(a[0] == b[0]);
            let mut ranges = vec![];
            for t in tris {
                for (x, y) in edges(t) {
                    if cross(&a, &b, x).is_zero() && cross(&a, &b, y).is_zero() {
                        let mut range = [&x[k], &y[k]];
                        range.sort();
                        ranges.push(range);
                    }
                }
            }
            ranges.sort();
            let mut span = [&a[k], &b[k]];
            span.sort();
            let [mut current, end] = span;
            for [lo, hi] in ranges {
                if lo > current {
                    break;
                }
                current = current.max(hi)
            }
            ensure(current >= end, "physical segment coverage")?;
        }
    }
    Ok(())
}
