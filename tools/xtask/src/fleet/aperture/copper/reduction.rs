use super::*;
// Only the two triangulations per component are prescribed. Certify both
// against reselected source coordinates before emitting the proxy.
fn certify(pts: &[Point], fan: &[Tri]) -> Result<Vec<usize>> {
    let cloud = pts.iter().copied().map(exact).collect::<Vec<_>>();
    let scale = contact::scale(cloud.iter());
    let points = cloud
        .iter()
        .map(|pt| contact::integer(pt, &scale))
        .collect::<Vec<_>>();
    crate::surface::certify(&points, scale, fan)?;
    Ok(fan
        .iter()
        .flatten()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}
fn furthest(v: &[Point], score: impl Fn(Point) -> f64) -> usize {
    let mut k = 0;
    for (i, &p) in v.iter().enumerate() {
        if score(p) > score(v[k]) {
            k = i
        }
    }
    k
}
fn choose(v: &[Point], limit: usize) -> Result<Vec<Point>> {
    if v.len() <= limit {
        return Ok(v.to_vec());
    }
    let a = v[0];
    let b = furthest(v, |p| norm(sub(p, a)));
    let axis = sub(v[b], a);
    let c = furthest(v, |p| norm(cross(axis, sub(p, a))));
    let normal = cross(axis, sub(v[c], a));
    let d = furthest(v, |p| dot(sub(p, a), normal).abs());
    let mut selected = BTreeSet::from([0, b, c, d]);
    if selected.len() != 4 {
        return Err("degenerate source subdivision".into());
    }
    while selected.len() < limit {
        let i = furthest(v, |p| {
            selected
                .iter()
                .map(|&i| norm(sub(p, v[i])))
                .fold(f64::INFINITY, f64::min)
        });
        if !selected.insert(i) {
            return Err("exhausted distinct vertices".into());
        }
    }
    Ok(selected.into_iter().map(|i| v[i]).collect())
}
pub(super) fn reduce(m: &Mesh, p: &Value) -> Result<Draft> {
    let mut groups = BTreeMap::<Slot, Vec<Point>>::new();
    let parts: BTreeMap<usize, usize> = serde_json::from_value(p["parts"].clone())?;
    for &face in &m.triangles {
        let part = index(&m.source["groups"][face[0]])?
            .checked_sub(501)
            .ok_or("bad group")?;
        if let Some(&key) = parts.get(&part) {
            let tri = face.map(|i| m.points[i]);
            groups.entry(group(key, tri)).or_default().extend(tri);
        }
    }
    if groups.keys().map(|v| v.0).collect::<BTreeSet<_>>() != parts.values().copied().collect() {
        return Err("lost major part".into());
    }
    let fans: Vec<Vec<Tri>> = serde_json::from_str(include_str!("reductions.json"))?;
    if fans.len() != groups.len() * 2 {
        return Err("missing reduction topology".into());
    }
    let mut draft = Draft::default();
    for ((slot, mut pts), pair) in groups.into_iter().zip(fans.as_chunks::<2>().0) {
        pts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        pts.dedup();
        let outer = certify(&pts, &pair[0])?
            .into_iter()
            .map(|i| pts[i])
            .collect::<Vec<_>>();
        let limit = match slot.0 {
            0 => 32,
            2..=4 => 8,
            _ => 12,
        };
        let reduced = choose(&outer, limit)?;
        let used = certify(&reduced, &pair[1])?;
        let mut remap = BTreeMap::new();
        for i in used {
            remap.insert(i, draft.vertices.len());
            draft.vertices.push(reduced[i]);
            draft.groups.push(slot);
        }
        let mut faces = vec![];
        for f in &pair[1] {
            let mut indices = f.map(|i| remap[&i]);
            let k = if indices[1] < indices[0] { 1 } else { 0 };
            let j = if indices[2] < indices[k] { 2 } else { k };
            indices.rotate_left(j);
            faces.push(indices);
        }
        faces.sort_unstable();
        draft.triangles.extend(faces);
    }
    if draft.triangles.len() != 512 || draft.vertices.len() != 324 {
        return Err("wrong derived mesh size".into());
    }
    Ok(draft)
}
