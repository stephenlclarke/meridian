use super::*;
type Box3 = [[f64; 2]; 3];
fn boxes(verts: impl Iterator<Item = (Point, u8)>) -> Vec<Box3> {
    let mut points = BTreeMap::<u8, Vec<Point>>::new();
    for (p, i) in verts {
        points.entry(i).or_default().push(p)
    }
    points.values().map(|v| bounds(v)).collect()
}
fn net([start, end]: [Point; 2], groups: &[Box3]) -> Result<f64> {
    let path = bounds(&[start, end]);
    let gap = groups
        .iter()
        .map(|g| {
            g.iter()
                .zip(path)
                .map(|([a, b], [x, y])| (a - y).max(x - b))
                .fold(0., f64::max)
                - 0.02
                - 0.10
        })
        .fold(f64::INFINITY, f64::min);
    let mm = ((gap - 0.001) * 1000.).floor();
    if mm <= 0. {
        return Err("blocked aft channel".into());
    }
    Ok(mm / 1000.)
}
pub(in crate::fleet) fn hit(mesh: &Mesh, [start, end]: [Point; 2]) -> Result<Value> {
    let axes = (0..3).filter(|&i| start[i] == end[i]).collect::<Vec<_>>();
    let &[a, b] = axes.as_slice() else {
        return Err("non-axial route".into());
    };
    let axis = 3 - a - b;
    let mut best = None;
    for (i, f) in mesh.triangles.iter().enumerate() {
        let [p, q, s] = f.map(|i| mesh.points[i]);
        let det = (q[a] - p[a]) * (s[b] - p[b]) - (q[b] - p[b]) * (s[a] - p[a]);
        if det.abs() < 1e-10 {
            continue;
        }
        let u = ((start[a] - p[a]) * (s[b] - p[b]) - (start[b] - p[b]) * (s[a] - p[a])) / det;
        let v = ((q[a] - p[a]) * (start[b] - p[b]) - (q[b] - p[b]) * (start[a] - p[a])) / det;
        if u.min(v).min(1. - u - v) < 0. {
            continue;
        }
        let t = (p[axis] + u * (q[axis] - p[axis]) + v * (s[axis] - p[axis]) - start[axis])
            / (end[axis] - start[axis]);
        let row = (t, i, u, v);
        if (0. ..=1.).contains(&t) && best.is_none_or(|x| row < x) {
            best = Some(row)
        }
    }
    let (t, i, u, v) = best.ok_or("no mesh contact")?;
    if t.min(1. - t).min(u).min(v).min(1. - u - v) <= 0. {
        return Err("non-strict contact".into());
    }
    let p: Point = std::array::from_fn(|i| start[i] + t * (end[i] - start[i]));
    Ok(json!({"face":i,"fraction":t,"pointMetres":p,"barycentric":[1.-u-v,u,v]}))
}
pub(super) fn report([d, n, c]: [&Mesh; 3], dg: &[u8], ng: &[u8]) -> Result<(Vec<Value>, Value)> {
    let detail = d.points.iter().copied().zip(dg.iter().copied());
    let original = boxes(
        detail
            .clone()
            .chain(n.points.iter().copied().zip(ng.iter().copied())),
    );
    let cg: Vec<u8> = serde_json::from_value(c.source["groups"].clone())?;
    let derived = boxes(detail.chain(c.points.iter().copied().zip(cg)));
    let mut clear = vec![];
    let mut openings = vec![];
    let mut contacts = vec![];
    for (name, a, b) in [
        ("starboard-aft-channel", [89, 0, -180], [89, 0, -115]),
        ("port-aft-channel", [-89, 0, -180], [-89, 0, -115]),
        ("stern-cross-channel", [-89, 0, -158], [89, 0, -158]),
        ("under-fuselage-contact", [10, -80, -40], [10, 10, -40]),
        (
            "starboard-nacelle-contact",
            [190, -3, -130],
            [115, -3, -130],
        ),
        ("port-nacelle-contact", [-190, -3, -130], [-115, -3, -130]),
    ] {
        let path = [a, b].map(|p| p.map(|i| f64::from(i * 60) / 611.));
        let route = json!({"name":name,"start":path[0],"end":path[1],"radiusMetres":0.1});
        if name.ends_with("channel") {
            openings.push(json!({"route":route,"originalNetMetres":net(path,&original)?,"candidateNetMetres":net(path,&derived)?}));
            clear.push(route)
        } else {
            contacts.push(json!({"route":route,"detailed":hit(d,path)?,"archivedNative":hit(n,path)?,"derivedNative":hit(c,path)?}));
        }
    }
    Ok((clear, json!({"openings":openings,"contacts":contacts})))
}
