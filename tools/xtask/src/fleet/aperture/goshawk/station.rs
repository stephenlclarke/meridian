use super::*;
fn gap(pieces: &[Vec<P>], cloud: &[P], axes: &Value) -> Result<i64> {
    let axes: Vec<[i64; 3]> = serde_json::from_value(axes.clone())?;
    if axes.len() != pieces.len() {
        return Err("wrong axis count".into());
    }
    let scale = contact::scale(pieces.iter().flatten().chain(cloud));
    let convert = |pts: &[P]| {
        pts.iter()
            .map(|p| contact::integer(p, &scale))
            .collect::<Vec<_>>()
    };
    let obstacle = convert(cloud);
    let mut min = i64::MAX;
    for (piece, axis) in pieces.iter().zip(axes) {
        min = min.min(
            contact::clearance(&convert(piece), &obstacle, &axis.map(Z::from), &scale)?
                .to_i64()
                .ok_or("clearance overflow")?,
        );
    }
    Ok(min)
}
fn station_gap(
    hull: &[contact::Bounds],
    boxes: &[contact::Bounds],
    x: Q,
    mut travel: [Q; 2],
) -> Result<Value> {
    travel.sort();
    let mut least = None;
    for [lo, hi] in hull {
        let low = [&x - &hi[0], lo[1].clone(), &travel[0] - &hi[2]];
        let high = [&x - &lo[0], hi[1].clone(), &travel[1] - &lo[2]];
        for (i, [a, b]) in boxes.iter().enumerate() {
            let g = (0..3)
                .map(|k| (&a[k] - &high[k]).max(&low[k] - &b[k]))
                .max()
                .ok_or("missing bound")?;
            let candidate = (g, i);
            if least.as_ref().is_none_or(|p| candidate < *p) {
                least = Some(candidate)
            }
        }
    }
    let (distance, i) = least.ok_or("no station")?;
    Ok(
        json!({"guardedClearanceMillimetres":(distance*Z::from(1000)).floor().to_integer().to_i64().ok_or("distance overflow")?-21,"limitingFace":i}),
    )
}
pub(super) fn report(out: &Outputs) -> Result<Value> {
    let data = parse(&fs::read(
        root().join("integration/sh009-goshawk-mk2/SH009-FIXTURES.json"),
    )?)?;
    let raw = fs::read(root().join("assets/legacy/sh028.physics"))?;
    if data["hull"] != "SH009"
        || data["station"] != "SH028"
        || data["paddingForProofMetres"] != 0.021
        || data["sourcePins"]["assets/legacy/sh028.physics"] != sha(&raw)
    {
        return Err("changed station".into());
    }
    for k in [VERT, SLOTS] {
        if data["sourcePins"][format!("assets/fleet/sh009/{k}")] != sha(&out[k]) {
            return Err("changed source".into());
        }
    }
    let points = stream::points(&out[VERT][16..])?
        .into_iter()
        .map(exact)
        .collect::<Vec<_>>();
    let slots = &out[SLOTS];
    let mut pieces = vec![vec![]; 73];
    for (p, &slot) in points.iter().zip(slots) {
        pieces[usize::from(slot)].push(p.clone())
    }
    let channel = &data["channel"];
    let channel_gap = clearance(
        &json!({"axes":channel["separatingAxes"],"triangle":channel["triangleMetres"],"translationZ":channel["hullTranslationZMetres"]}),
        &pieces,
    )?;
    if channel_gap < 1460
        || json!(floats(
            points[index(&channel["armsContactVertex"])?].clone()
        )?) != channel["armsContactMetres"]
    {
        return Err("changed channel".into());
    }
    let mut ventral = vec![];
    for row in array(&data["ventralMergeControls"])? {
        let [a, b]: [usize; 2] = serde_json::from_value(row["sourceVertices"].clone())?;
        let p = from_fn(|i| (&points[a][i] + &points[b][i]) / Z::from(2));
        if slots[a] == slots[b] || json!(floats(p.clone())?) != row["pointMetres"] {
            return Err("changed ventral witness".into());
        }
        ventral.push(gap(&pieces, &[p], &row["separatingAxes"])?);
    }
    let count = u32::from_le_bytes(raw[8..12].try_into()?) as usize;
    stream::header(&raw, "MPHYS001", [count, 488])?;
    let (bytes, indices) = raw[16..].split_at(24 * count);
    let station = stream::points(bytes)?
        .into_iter()
        .map(exact)
        .collect::<Vec<_>>();
    let faces = stream::faces(indices, count)?;
    let boxes = faces
        .iter()
        .map(|f| contact::bounds(&f.map(|i| station[i].clone())))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let hull = pieces
        .iter()
        .map(|p| contact::bounds(p))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let dock = &data["stationContact"];
    let travel = |k: &str| -> Result<_> {
        let [a, b]: [f64; 2] = serde_json::from_value(dock[k].clone())?;
        Ok([q(a)?, q(b)?])
    };
    let z = travel("lipActorZMetres")?;
    let x = q(num(&dock["lipActorXMetres"])?)?;
    let before = station_gap(&hull, &boxes, x.clone(), [z[0].clone(), z[0].clone()])?;
    let aligned = station_gap(&hull, &boxes, Q::zero(), travel("alignedActorZMetres")?)?;
    if ventral.len() != 2
        || ventral.iter().any(|x| *x < 613)
        || index(&before["guardedClearanceMillimetres"])? < 978
        || index(&aligned["guardedClearanceMillimetres"])? < 44400
    {
        return Err("lost clearances".into());
    }
    let f = faces[index(&dock["face"])?];
    let (t, p, w) = contact::lip(
        &f.map(|i| station[i].clone()),
        &points[index(&dock["hullVertex"])?],
        x,
        z,
    )?;
    Ok(
        json!({"channelClearanceMillimetres":channel_gap,"ventralClearanceMillimetres":ventral,"lipStart":before,"alignedStationSweep":aligned,"lipIntersection":{"triangleVertices":f,"intersectionMetres":floats(p)?,"sweepFraction":real(t)?,"barycentric":floats(w)?}}),
    )
}
#[cfg(test)]
#[test]
fn reject_partial_clearance_and_edge_hits() -> Result<()> {
    let piece = [vec![exact([0.; 3]), exact([1.; 3])]];
    let axes = json!([[1, 0, 0]]);
    let mut cloud = [[2., 0., 0.], [3., 0., 0.]].map(exact);
    assert_eq!(gap(&piece, &cloud, &axes)?, 979);
    cloud[1] = exact([0.; 3]);
    assert!(gap(&piece, &cloud, &axes).is_err());
    let t = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]].map(exact);
    let check = |y| {
        contact::lip(
            &t,
            &exact([0., y, 0.]),
            q(0.25).unwrap_or_default(),
            [Q::from_integer((-1).into()), Q::from_integer(1.into())],
        )
    };
    let (f, _, w) = check(0.25)?;
    assert_eq!(real(f)?, 0.5);
    assert_eq!(floats(w)?, [0.5, 0.25, 0.25]);
    assert!(check(0.).is_err());
    Ok(())
}
