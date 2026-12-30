//! Split the open bow into twelve sectors. Only points on a seam may
//! acquire two indices. Keep the original triangle winding and UV order.
use super::*;

fn sector(triangle: Face, width: usize, rings: usize) -> Result<usize> {
    let mut r = triangle.map(|v| v / width);
    r.sort_unstable();
    match (r[0], r[2]) {
        (0, 0) => Ok(0),
        (a, b) if a == b && b + 1 == rings => Ok(11),
        (a, b) if b == a + 1 => Ok((2 * a + 1) * 6 / (rings - 1)),
        _ => Err("invalid Lanner bow interval".into()),
    }
}

fn partition(a: &mut Assembly, m: &Mesh, parts: &Value, width: usize) -> Result<Value> {
    let mut v = 0;
    let mut f = 0;
    let mut counts = BTreeMap::new();
    let mut ids = BTreeMap::new();
    let mut vertices = vec![];
    let mut faces = vec![];
    let split = a.groups.len();
    for part in array(parts)? {
        let name = string(&part["name"])?;
        let n = counts.entry(name).or_insert(0usize);
        *n += 1;
        let count = index(&part["vertexCount"])?;
        let end = v + count;
        let stop = f + index(&part["faceCount"])?;
        if part["vertexStart"] != v
            || part["faceStart"] != f
            || end > m.points.len()
            || stop > m.triangles.len()
        {
            return Err("changed part ranges".into());
        }
        let bow = name == "open curved loop" && *n == 1;
        if bow && (v != 0 || !count.is_multiple_of(width) || count / width < 13) {
            return Err("changed bow rings".into());
        }
        for &t in &m.triangles[f..stop] {
            if !t.iter().all(|i| (v..end).contains(i)) {
                return Err("cross-part triangle".into());
            }
            let key = if bow {
                (
                    format!("open-bow-sector-{:02}", sector(t, width, count / width)?),
                    1,
                )
            } else {
                (name.to_owned(), *n)
            };
            let slot = a.slots.iter().position(|s| s == &key).unwrap_or_else(|| {
                a.slots.push(key);
                a.slots.len() - 1
            });
            let group = u8::try_from(slot)?;
            let tri = t.map(|old| {
                *ids.entry((old, group)).or_insert_with(|| {
                    a.points.push(m.points[old]);
                    a.groups.push(group);
                    vertices.push(m.source["vertices"][old].clone());
                    vertices.len() - 1
                })
            });
            faces.push(tri);
        }
        f = stop;
        v = end;
    }
    if v != m.points.len()
        || f != m.triangles.len()
        || ids.keys().map(|k| k.0).collect::<BTreeSet<_>>().len() != v
    {
        return Err("unreferenced point or part".into());
    }
    Ok(json!({"vertices":vertices,"triangles":faces,"groups":a.groups[split..]}))
}

pub(super) fn split(
    a: &mut Assembly,
    pack: &Pack,
    reduced: bool,
    d: &Mesh,
    low: &Mesh,
    parts: &Value,
) -> Result<()> {
    let detail = partition(a, d, &pack.owners["models"]["design"]["parts"], 12)?;
    a.split = a.points.len();
    let native = partition(a, low, parts, if reduced { 4 } else { 8 })?;
    if a.slots.len() != 75 || reduced && [a.split, a.points.len() - a.split] != [1608, 308] {
        return Err("wrong split counts".into());
    }
    a.partition = Some([detail, native]);
    Ok(())
}
