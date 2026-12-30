//! Preserve each authored corner while keeping convex supports outside the docking tunnel.
use super::*;
pub(super) fn entrance(source: &Value, archive: &Value) -> Result<()> {
    let dock = &source["nativeDocking"];
    let corners = array(&dock["aperture"])?;
    if corners.len() != 4
        || dock["center"]["z"] != 39
        || dock["tunnelDepth"] != 119
        || [(-32, -18), (-32, 18), (32, -18), (32, 18)]
            .iter()
            .any(|&(x, y)| {
                !corners
                    .iter()
                    .any(|c| c["x"] == x && c["y"] == y && c["z"] == 0)
            })
    {
        return Err("changed station entrance".into());
    }
    let current = &source["nativeDesign"];
    let archived = &archive["nativeDesign"];
    if array(&current["faces"])?.len() != 416
        || array(&archived["faces"])?.len() != 392
        || array(&current["vertices"])?.get(..224) != Some(array(&archived["vertices"])?.as_slice())
    {
        return Err("changed original station revisions".into());
    }
    Ok(())
}
fn separating_plane(points: &[Point]) -> (usize, f64) {
    let mut best = (0, f64::NEG_INFINITY);
    for (i, (axis, sign, limit)) in [(0, -1., 32.), (0, 1., 32.), (1, -1., 18.), (1, 1., 18.)]
        .into_iter()
        .enumerate()
    {
        let gap = points
            .iter()
            .map(|p| p[axis] * sign)
            .fold(f64::INFINITY, f64::min)
            - limit;
        if gap > best.1 {
            best = (i, gap)
        }
    }
    best
}
pub(super) fn split(source: &Value, start: usize) -> Result<(Value, usize)> {
    let m = Mesh::new(source, 1.)?;
    let (groups, count) = labels(&m, 0);
    let mut clouds = vec![vec![]; count];
    for (&g, &p) in groups.iter().zip(&m.points) {
        clouds[g].push(p)
    }
    let wraps = clouds
        .iter()
        .map(|c| separating_plane(c).1 < 1.)
        .collect::<Vec<_>>();
    let mut sectors = BTreeMap::new();
    let mut corners = BTreeMap::new();
    let mut vertices = vec![];
    let mut ids = vec![];
    let mut triangles = vec![];
    for tri in m.triangles {
        let g = groups[tri[0]];
        let sector = if wraps[g] {
            let pts = tri.map(|i| m.points[i]);
            let (plane, gap) = separating_plane(&pts);
            if gap < 1. {
                return Err("face enters reserved aperture".into());
            }
            let sum = |axis: usize| pts.iter().map(|p| p[axis]).sum::<f64>();
            Some((
                plane,
                (sum(1).atan2(sum(0)) * 8. / std::f64::consts::PI).floor() as i32,
            ))
        } else {
            None
        };
        let next = start + sectors.len();
        let group = *sectors.entry((g, sector)).or_insert(next);
        triangles.push(tri.map(|i| {
            *corners.entry((group, i)).or_insert_with(|| {
                vertices.push(&source["vertices"][i]);
                ids.push(group);
                vertices.len() - 1
            })
        }));
    }
    Ok((
        json!({"vertices":vertices,"triangles":triangles,"groups":ids}),
        start + sectors.len(),
    ))
}
pub(super) fn separation(doc: &Value) -> Result<f64> {
    let mut clouds = BTreeMap::new();
    for m in [&doc["detail"], &doc["native"]] {
        let vertices = array(&m["vertices"])?;
        let ids = array(&m["groups"])?;
        if ids.len() != vertices.len() || ids.is_empty() {
            return Err("missing station support".into());
        }
        for (g, p) in ids.iter().zip(vertices) {
            clouds
                .entry(index(g)?)
                .or_insert_with(Vec::new)
                .push(point(p)?)
        }
    }
    Ok(clouds
        .values()
        .map(|c| separating_plane(c).1)
        .fold(f64::INFINITY, f64::min))
}
pub(super) fn clearance(doc: &mut Value) -> Result<()> {
    // 1 metre before rounding leaves exactly 98 cm after the 2 cm allowance.
    if separation(doc)? < 1. {
        return Err("support bridges the station passage".into());
    }
    doc["schema"] = json!(1);
    doc["provenance"]["selectedNative"] = json!("Committed station geometry with two gate struts");
    doc["clearances"]=Value::Array([(0,0),(-32,-18),(-32,18),(32,-18),(32,18)].into_iter().enumerate().map(|(i,(x,y))|json!({"name":format!("axial-{i}"),"start":[x,y,-80],"end":[x,y,160],"radiusMetres":0.5})).collect());
    Ok(())
}
