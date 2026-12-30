use super::*;
fn link<T: Ord>(pairs: &[[T; 2]], boundary: bool, multiple: bool) -> Result<()> {
    let mut graph = BTreeMap::new();
    for [a, b] in pairs {
        graph.entry(a).or_insert_with(Vec::new).push(b);
        graph.entry(b).or_default().push(a);
    }
    ensure(
        !graph.is_empty() && graph.values().all(|n| n.len() <= 2),
        "invalid contact link",
    )?;
    while let Some((&first, _)) = graph.first_key_value() {
        let mut pending = vec![first];
        let mut ends = 0;
        while let Some(p) = pending.pop() {
            if let Some(n) = graph.remove(p) {
                ends += usize::from(n.len() == 1);
                pending.extend(n);
            }
        }
        ensure(
            ends == 2 * usize::from(boundary) && (multiple || graph.is_empty()),
            "disconnected contact link",
        )?;
    }
    Ok(())
}
pub(super) fn stars(v: &Value, tris: &[[P; 3]], protected: &BTreeSet<P>) -> Result<()> {
    let mut incidence = BTreeMap::new();
    let mut sectors = BTreeMap::new();
    for t in tris {
        for i in 0..3 {
            let p = &t[i];
            let next = &t[(i + 1) % 3];
            let mut edge = [p, next];
            edge.sort();
            incidence
                .entry(edge)
                .or_insert_with(Vec::new)
                .push(p < next);
            sectors
                .entry(p)
                .or_insert_with(Vec::new)
                .push([t[(i + 2) % 3].clone(), next.clone()]);
        }
    }
    let mut boundary = BTreeSet::new();
    for (e, d) in incidence {
        if d.len() == 1 {
            boundary.extend(e)
        } else {
            ensure(d.len() == 2 && d[0] != d[1], "edge incidence")?
        }
    }
    for row in array(&v["contactStars"])? {
        let p = point(&row["point"])?;
        let on = boundary.contains(&p);
        let neighbours = sectors.remove(&p).ok_or("contact point")?;
        ensure(
            row["boundaryPath"] == on
                && array(&row["sectors"])?
                    .iter()
                    .map(fixed::<2>)
                    .collect::<Result<Vec<_>>>()?
                    == neighbours,
            "contact stars",
        )?;
        link(&neighbours, on, protected.contains(&p))?;
    }
    ensure(sectors.is_empty(), "missing stars")
}
fn contains(tris: &[Tri], shell: &[usize], point: &V) -> Result<bool> {
    'ray: for i in 1..=8 * shell.len() + 1 {
        let n = Q::from_integer(i.into());
        let ray = [Q::one(), n.clone(), &n * &n];
        let mut inside = false;
        for &id in shell {
            let t = &tris[id];
            let [a, b, c] = t;
            let ab = sub(b, a);
            let ac = sub(c, a);
            let offset = sub(point, a);
            let norm = normal(t);
            let dist = dot(&norm, &offset);
            if dist.is_zero() {
                let k = axis(t);
                let tri = projected(t, k);
                let p = project(point, k);
                ensure(
                    edges(&tri).any(|(a, b)| (cross(a, b, &p) * area(&tri)).is_negative()),
                    "touching shells",
                )?;
            }
            let d = -dot(&norm, &ray);
            if d.is_zero() && dist.is_zero() {
                continue 'ray;
            }
            if !(dist * &d).is_positive() {
                continue;
            }
            let u = dot(&offset, &xyz(&ray, &ac));
            let v = dot(&ray, &xyz(&offset, &ab));
            let weights = [&u * &d, &v * &d, (&d - u - v) * &d];
            if weights.iter().any(Q::is_negative) {
                continue;
            }
            if weights.iter().any(Q::is_zero) {
                continue 'ray;
            }
            inside = !inside;
        }
        return Ok(inside);
    }
    Err("uncertified shell containment".into())
}
pub(super) fn closed(tris: &[Tri]) -> Result<()> {
    let mut oriented = BTreeMap::new();
    let mut sectors = BTreeMap::new();
    for (id, t) in tris.iter().enumerate() {
        for i in 0..3 {
            let p = &t[i];
            let q = &t[(i + 1) % 3];
            ensure(
                p != q && oriented.insert((p, q), id).is_none(),
                "duplicate surface edge",
            )?;
            sectors
                .entry(p)
                .or_insert_with(Vec::new)
                .push([&t[(i + 2) % 3], q]);
        }
    }
    for pairs in sectors.values() {
        link(pairs, false, false)?
    }
    let mut remaining = (0..tris.len()).collect::<BTreeSet<_>>();
    let mut shells = vec![];
    while let Some(&start) = remaining.first() {
        let mut pending = vec![start];
        let mut shell = vec![];
        while let Some(i) = pending.pop() {
            if remaining.remove(&i) {
                shell.push(i);
                for (p, q) in edges(&tris[i]) {
                    pending.push(*oriented.get(&(q, p)).ok_or("open surface")?);
                }
            }
        }
        shells.push(shell);
    }
    for (i, s) in shells.iter().enumerate() {
        let mut odd = false;
        for (j, other) in shells.iter().enumerate() {
            if i != j && contains(tris, other, &tris[s[0]][0])? {
                odd = !odd
            }
        }
        let v = s.iter().map(|&id| volume(&tris[id])).sum::<Q>();
        ensure(!v.is_zero() && v.is_negative() == odd, "shell winding")?;
    }
    Ok(())
}
