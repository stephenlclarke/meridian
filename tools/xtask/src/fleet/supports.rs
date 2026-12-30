//! Build collision memberships in creator order. A seam vertex belongs
//! to both adjacent spans. Studio uses one copy per (vertex, support).
use super::*;
use serde_json::json;

type Group = (String, usize, Option<usize>);
pub(super) type Row = [u8; 2];
const NONE: u8 = 255;
fn slot(keys: &mut Vec<Group>, key: Group) -> Result<u8> {
    if let Some(i) = keys.iter().position(|k| k == &key) {
        return Ok(i as u8);
    }
    if keys.len() >= usize::from(NONE) {
        return Err("too many collision supports".into());
    }
    keys.push(key);
    Ok((keys.len() - 1) as u8)
}
fn span(first: u8, count: usize, segments: usize, row: usize, closed: bool) -> Row {
    let a = if closed {
        (row + segments - 1) % segments
    } else {
        row.saturating_sub(1)
    };
    let b = row.min(segments - 1);
    let idx = |v| first + (v * count / segments) as u8;
    let (l, r) = (idx(a), idx(b));
    if l == r {
        [l, NONE]
    } else {
        [l.min(r), l.max(r)]
    }
}
fn ring(id: &str, level: usize, group: &Group) -> Option<(u8, usize, usize, usize)> {
    let (start, spans, shape) = match (id, group.0.as_str()) {
        ("sh086", "closed loop") => (0, 8, (16, 4)),
        ("sh098", "radial structural collar") => (8 * (group.1 - 1), 8, (8, 3)),
        ("sh105" | "sh106", "closed shuttle loop") => (0, 24, (24, 4)),
        _ => return None,
    };
    let (major, minor) = [(48, 12), (24, 8), shape][level];
    Some((start as u8, spans, major, minor))
}
fn arc(
    keys: &mut Vec<Group>,
    group: Group,
    level: usize,
    n: usize,
    faces: usize,
) -> Result<Vec<Row>> {
    let minor = [12, 8, 4][level];
    let closed = faces == n * 2;
    let count = if closed { 8 } else { 6 };
    if !n.is_multiple_of(minor)
        || n / minor < count + usize::from(!closed)
        || (!closed && faces + 4 != 2 * n)
    {
        return Err("wrong arc lattice".into());
    }
    let rows = n / minor;
    let segments = rows - usize::from(!closed);
    let first = slot(keys, (group.0.clone(), group.1, Some(0)))?;
    for i in 1..count {
        if slot(keys, (group.0.clone(), group.1, Some(i)))? != first + i as u8 {
            return Err("changed arc partition".into());
        }
    }
    Ok((0..n)
        .map(|i| span(first, count, segments, i / minor, closed))
        .collect())
}
fn shared(members: &[Row], f: [usize; 3]) -> Result<u8> {
    members[f[0]]
        .into_iter()
        .find(|s| *s != NONE && members[f[1]].contains(s) && members[f[2]].contains(s))
        .ok_or_else(|| "triangle crosses local supports".into())
}
fn assign(
    id: &str,
    level: usize,
    mesh: &Mesh,
    parts: &[Value],
    keys: &mut Vec<Group>,
) -> Result<Vec<Row>> {
    let mut counts = BTreeMap::new();
    let mut prev = None;
    let mut groups = Vec::new();
    let mut next = 0;
    let mut rings = 0;
    for (part_no, p) in parts.iter().enumerate() {
        let name = string(&p["name"])?;
        let n = index(&p["vertexCount"])?;
        let faces = index(&p["faceCount"])?;
        let start = groups.len();
        let range = start..start + n;
        if index(&p["vertexStart"])? != start
            || index(&p["faceStart"])? != next
            || range.end > mesh.points.len()
            || mesh
                .triangles
                .get(next..next + faces)
                .is_none_or(|rows| rows.iter().flatten().any(|v| !range.contains(v)))
        {
            return Err("invalid creator ranges".into());
        }
        next += faces;
        let ordinal = counts.entry(name).or_insert(0usize);
        *ordinal += 1;
        let mut key = (
            name.to_owned(),
            p.get("originalOccurrence")
                .filter(|_| id <= "sh127")
                .map(index)
                .transpose()?
                .unwrap_or(*ordinal),
            None,
        );
        if id == "sh076" {
            key.1 = part_no;
        } else if id <= "sh127"
            && let Some((parent, _)) = name.rsplit_once("/recess-service-strut-")
        {
            key = prev
                .clone()
                .filter(|g: &Group| g.0 == parent)
                .ok_or("strut outside service well")?;
        } else {
            prev = name.contains("/service-well-").then(|| key.clone());
        }
        if let Some((offset, k, major, minor)) = ring(id, level, &key) {
            if n != major * minor {
                return Err("changed ring sampling".into());
            }
            rings += 1;
            groups.extend((0..n).map(|i| span(offset, k, major, i / minor, true)));
        } else if matches!(id, "sh088" | "sh089") && part_no == 0 {
            let (major, minor) = [(45, 12), (23, 8), (13, 4)][level];
            if name != "open curved loop" || n != major * minor {
                return Err("changed arc sampling".into());
            }
            rings += 1;
            // Each cut lies on the nearest original row. The two end caps
            // have one owner, and interior cuts share both neighbours.

            let cuts: [usize; 13] = std::array::from_fn(|i| (i * (major - 1) + 6) / 12);
            groups.extend((0..n).map(|i| {
                let row = i / minor;
                let j = (cuts.partition_point(|&c| c <= row) - 1).min(11);
                if j > 0 && cuts[j] == row {
                    [(j - 1) as u8, j as u8]
                } else {
                    [j as u8, NONE]
                }
            }));
        } else if id == "sh142" && part_no < 2 {
            if name != "closed structural hoop" || n != [576, 192, 32][level] {
                return Err("wrong hoop sampling".into());
            }
            groups.extend(arc(keys, key, level, n, faces)?);
        } else if id >= "sh152"
            && p["creatorMethod"]
                .as_str()
                .is_some_and(|s| s.starts_with("Mesh.torus"))
        {
            groups.extend(arc(keys, key, level, n, faces)?);
        } else {
            let s = slot(keys, key)?;
            groups.extend(std::iter::repeat_n([s, NONE], n));
        }
    }
    let expected = match id {
        "sh098" => 2,
        "sh086" | "sh088" | "sh089" | "sh105" | "sh106" => 1,
        _ => 0,
    };
    if rings != expected || next != mesh.triangles.len() || groups.len() != mesh.points.len() {
        return Err("incomplete creator coverage".into());
    }
    for &face in &mesh.triangles {
        shared(&groups, face)?;
    }
    Ok(groups)
}
pub(super) fn studio(mesh: &Mesh, members: &[Row], width: usize) -> Result<Value> {
    if width == 1 {
        return Ok(
            json!({"vertices":mesh.points,"triangles":mesh.triangles,"groups":members.iter().map(|m|m[0]).collect::<Vec<_>>()}),
        );
    }
    let mut vertices = vec![];
    let mut groups = vec![];
    let mut triangles = vec![];
    let mut map = BTreeMap::new();
    for &face in &mesh.triangles {
        let s = shared(members, face)?;
        triangles.push(face.map(|i| {
            *map.entry((i, s)).or_insert_with(|| {
                groups.push(s);
                vertices.push(mesh.points[i]);
                vertices.len() - 1
            })
        }));
    }
    Ok(json!({"vertices":vertices,"triangles":triangles,"groups":groups}))
}

pub(super) fn build(
    id: &str,
    meshes: [&Mesh; 3],
    owners: [&Value; 3],
    profile: &Value,
) -> Result<(Vec<String>, [Vec<Row>; 3])> {
    let mut keys = Vec::new();
    let mut names = Vec::new();
    match id {
        "sh098" => {
            for end in ["aft", "forward"] {
                names.extend((1..=8).map(|i| format!("{end} collar span {i}")))
            }
        }
        "sh086" => names.extend((1..=8).map(|i| format!("closed loop span {i}"))),
        "sh088" | "sh089" => names.extend((1..=12).map(|i| format!("open arc span {i}"))),
        "sh105" | "sh106" => names.extend((1..=24).map(|i| format!("shuttle loop span {i}"))),
        _ => {}
    }
    for s in &names {
        keys.push((s.clone(), 0, None))
    }
    let mut groups = Vec::new();
    for (i, level) in ["detailed", "archivedNative", "candidateNative"]
        .iter()
        .enumerate()
    {
        let m = meshes[i];
        let parts = array(owners[i])?;
        if profile["levels"][level] != json!([m.points.len(), m.triangles.len(), parts.len()]) {
            return Err(format!("changed {id} {level} inventory").into());
        }
        groups.push(assign(id, i, m, parts, &mut keys)?);
    }
    for (name, ordinal, span) in keys.iter().skip(names.len()) {
        let bare_label = if profile["width"] == 2
            && !matches!(
                id,
                "sh086" | "sh088" | "sh089" | "sh098" | "sh105" | "sh106"
            ) {
            *ordinal == 1
        } else {
            keys.iter().filter(|k| k.0 == *name).count() == 1
        };
        names.push(if let Some(arc) = span {
            format!("{name} {ordinal} span {}", arc + 1)
        } else if bare_label {
            name.clone()
        } else {
            if matches!(id, "sh088" | "sh089") {
                format!("{name} [{ordinal}]")
            } else {
                format!("{name} ({ordinal})")
            }
        })
    }
    if names.len() != index(&profile["groups"])?
        || names
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != names.len()
        || groups.iter().flatten().filter(|row| row[1] != NONE).count() != index(&profile["seams"])?
    {
        return Err(format!("wrong {id} group or seam inventory").into());
    }
    Ok((names, groups.try_into().map_err(|_| "missing mesh")?))
}

type Original = (Vec<String>, Vec<u8>, Vec<u8>);
pub(super) fn original(
    key: &str,
    meshes: [&Mesh; 2],
    owner: &Value,
    p: &Value,
) -> Result<Original> {
    let mut keys = vec![];
    let mut levels = [vec![], vec![]];
    for (i, lod) in ["design", "nativeDesign"].iter().enumerate() {
        let mesh = meshes[i];
        let parts = array(&owner[lod]["parts"])?;
        let refs = &p["levels"][if i == 0 { "detailed" } else { "native" }];
        if *refs != json!([mesh.points.len(), mesh.triangles.len(), parts.len()]) {
            return Err("invalid original counts".into());
        }
        let rows = assign(key, i, mesh, parts, &mut keys)?;
        for row in rows {
            let mut slot = row[0];
            if key == "sh076" && i == 0 {
                slot = u8::try_from(index(&p["detailed"][slot as usize])?)?;
            }
            levels[i].push(slot);
        }
        if key == "sh076" {
            keys.clear()
        }
    }
    let names: Vec<String> = if key == "sh076" {
        serde_json::from_value(p["labels"].clone())?
    } else {
        keys.into_iter()
            .map(|(name, n, _)| format!("{name}[{n}]"))
            .collect()
    };
    if names.len() != index(&p["groups"])? {
        return Err("invalid support count".into());
    }
    let [a, b] = levels;
    Ok((names, a, b))
}
// Keep the artwork partition intact for the hulls with separate collision
// streams. A collar contributes one span per sector and shares boundary rows.
pub(super) struct Partition {
    pub names: Vec<String>,
    pub rows: Vec<Row>,
}

pub(super) fn partition(
    id: &str,
    slots: &[String],
    levels: [(&Mesh, &[u8]); 2],
    p: &Value,
) -> Result<Partition> {
    let mut order: Vec<_> = slots.iter().enumerate().collect();
    let collars = array(&p["collars"])?;
    let collar = |s: &str| collars.iter().any(|v| v == s);
    let grouped = matches!(id, "sh130" | "sh147");
    if grouped {
        order.sort_by_key(|(_, s)| !collar(s))
    }
    let mut names = vec![];
    let mut rows = vec![[NONE; 2]; levels.iter().map(|(_, v)| v.len()).sum()];
    for (slot, name) in order {
        let first = u8::try_from(names.len())?;
        let wing = id == "sh055" && name.ends_with("-wing");
        let ring = collar(name);
        if wing {
            names.extend((1..=2).map(|i| format!("{name}-{i}")))
        } else if ring {
            names.extend((1..=8).map(|i| {
                if grouped {
                    format!("{name} span {i}")
                } else {
                    format!("{name}-span-{i}")
                }
            }))
        } else {
            names.push(name.clone())
        }
        let mut offset = 0;
        for (level, (_, members)) in levels.iter().enumerate() {
            let vertices = members
                .iter()
                .enumerate()
                .filter_map(|(i, &s)| (s as usize == slot).then_some(offset + i))
                .collect::<Vec<_>>();
            let (major, minor) = [(64, 12), (8, 4)][level];
            if (ring
                && (vertices.len() != major * minor
                    || grouped && vertices.windows(2).any(|w| w[1] != w[0] + 1)))
                || wing && vertices.len() != [360, 20][level]
            {
                return Err("wrong wing or collar sampling".into());
            }
            for (i, &v) in vertices.iter().enumerate() {
                rows[v] = if wing {
                    let row = i / minor;
                    let (lo, hi) = [(14, 16), (2, 3)][level];
                    if row < lo {
                        [first, NONE]
                    } else if row < hi {
                        [first, first + 1]
                    } else {
                        [first + 1, NONE]
                    }
                } else if ring {
                    span(first, 8, major, i / minor, true)
                } else {
                    [first, NONE]
                };
            }
            offset += members.len();
        }
    }
    if names.len() != index(&p["supports"])?
        || rows.iter().any(|v| v[0] == NONE)
        || rows.iter().filter(|v| v[1] != NONE).count() != index(&p["seams"])?
    {
        return Err("wrong dual support count".into());
    }
    let mut offset = 0;
    for (mesh, members) in levels {
        for &f in &mesh.triangles {
            shared(&rows[offset..], f)?;
        }
        offset += members.len();
    }
    Ok(Partition { names, rows })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_rings_wrap_and_open_arc_ends_do_not() {
        assert_eq!(span(8, 8, 24, 0, true), [8, 15]);
        assert_eq!(span(8, 8, 24, 3, true), [8, 9]);
        assert_eq!(span(0, 6, 12, 0, false), [0, NONE]);
        assert_eq!(span(0, 6, 12, 12, false), [5, NONE]);
        assert_eq!(span(0, 6, 12, 2, false), [0, 1]);
    }
    #[test]
    fn crossing_a_seam_requires_a_shared_span() {
        let rows = [[1, 2], [2, NONE], [2, 3], [3, NONE]];
        assert_eq!(shared(&rows, [0, 1, 2]).ok(), Some(2));
        assert!(shared(&rows, [0, 1, 3]).is_err());
    }
}
