//! SH008 exposure, original wells, fixed-point clearance and two-source bounds.
use super::*;
const START: [usize; 4] = [1288, 2380, 236, 2152];
#[derive(Deserialize)]
struct Controls {
    channel: Vec<[i64; 3]>,
    fans: Vec<Fan>,
    planes: Vec<Vec<[i64; 3]>>,
}
fn least<'a>(
    parts: impl Iterator<Item = &'a Piece>,
    axes: &[[i64; 3]],
    probes: &[Point],
    factor: i64,
    guard: i64,
) -> ResultOf<(i64, usize)> {
    let mut best = (i64::MAX, 0);
    let mut count = 0;
    for (i, p) in parts.enumerate() {
        count += 1;
        let axis = axes.get(i).ok_or("missing plane")?.map(Z::from);
        let norm = mesh::dot(&axis, &axis);
        let project = |v: &Point| mesh::dot(v, &axis);
        let gap = probes.iter().map(project).min().ok_or("missing probe")?
            - p.points.iter().map(project).max().ok_or("empty piece")? * factor;
        if norm <= Z::from(0) || gap <= Z::from(0) {
            return Err("lost separation".into());
        }
        let mm = (((&gap * &gap) / norm).sqrt() * 1000i64 / (scale() * factor))
            .to_i64()
            .ok_or("invalid clearance")?
            - guard;
        best = best.min((mm, i));
    }
    if count == 0 || count != axes.len() || best.0 <= 0 {
        return Err("missing clearance".into());
    }
    Ok(best)
}
fn center(s: &Source, start: usize) -> Point {
    from_fn(|i| {
        s.cloud[start..start + 4]
            .iter()
            .map(|&p| exact(p)[i].clone())
            .sum()
    })
}
fn prototype(s: &Source, pieces: &[Piece], c: &Controls) -> ResultOf<Value> {
    let slots = START
        .map(|v| {
            s.groups
                .iter()
                .position(|g| g.first() == Some(&v))
                .ok_or("unassigned well")
        })
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let mut prop = pieces
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (!slots.contains(&i)).then_some((s.labels[i].clone(), p)))
        .collect::<Vec<_>>();
    let mut additions = vec![];
    let mut fans = c.fans.iter();
    for &slot in &slots {
        let ids = &s.groups[slot];
        let start = ids[0];
        if !matches!(ids.len(), 12 | 36) || ids.iter().copied().ne(start..start + ids.len()) {
            return Err("wrong well range".into());
        }
        let mut parts = vec![];
        for i in 0..4 {
            let j = (i + 1) % 4;
            parts.push((
                format!("wall-{i}"),
                [i, j, i + 4, j + 4, i + 8, j + 8]
                    .map(|v| v + start)
                    .to_vec(),
            ));
        }
        parts.push(("back-and-floor".into(), ids[4..12].to_vec()));
        for (i, g) in ids[12..].as_chunks::<8>().0.iter().enumerate() {
            parts.push((format!("strut-{i}"), g.to_vec()))
        }
        for face in s.faces.iter().filter(|t| ids.contains(&t[0])) {
            if !parts
                .iter()
                .any(|(_, g)| face.iter().all(|v| g.contains(v)))
            {
                return Err("uncovered well face".into());
            }
        }
        for (name, g) in parts {
            let pts = g.iter().map(|&v| s.cloud[v]).collect::<Vec<_>>();
            let fan = fans.next().ok_or("missing replacement topology")?;
            if fan.iter().flatten().any(|&i| i >= pts.len()) {
                return Err("invalid replacement".into());
            }
            additions.push((
                format!("{}/{name}", s.labels[slot]),
                piece(0, &pts, &vec![0; pts.len()], fan)?,
            ));
        }
    }
    prop.extend(additions.iter().map(|(n, p)| (n.clone(), p)));
    if fans.next().is_some() || c.planes.len() != 4 {
        return Err("extra replacement".into());
    }
    let mut controls = vec![];
    for (start, axes) in START.into_iter().zip(&c.planes) {
        let (mm, i) = least(
            prop.iter().map(|(_, p)| *p),
            axes,
            &[center(s, start)],
            4,
            20,
        )?;
        controls.push(json!({"globalRimStartVertex":start,"limitingPiece":prop[i].0,"certifiedMouthClearanceMillimetres":mm}));
    }
    Ok(
        json!({"status":"SOURCE_ONLY_FEASIBILITY;NOT_RUNTIME_GEOMETRY","prototypePieces":prop.len(),"replacedPieces":slots.iter().map(|&i|&s.labels[i]).collect::<Vec<_>>(),"sourceContainment":"Every original triangle of the four replaced pieces fits one replacement formed from its original vertices.","controls":controls}),
    )
}
fn mouths(s: &Source, start: usize) -> ResultOf<Value> {
    let mean =
        |a: usize| -> V { from_fn(|j| s.cloud[a..a + 4].iter().map(|p| p[j]).sum::<f64>() / 4.) };
    let p = mean(start);
    let edge = |i| search::difference(s.cloud[start + i], s.cloud[start]);
    let len = |p| dot(p, p).sqrt();
    let (u, v) = (edge(1), edge(3));
    let n = from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        u[j] * v[k] - v[j] * u[k]
    });
    let depth = dot(
        search::difference(mean(start + 4), p),
        n.map(|v| v / len(n)),
    )
    .abs();
    Ok(
        json!({"source":DOMAINS[usize::from(start>=2072)],"startVertex":start%2072,"mouthPointMetres":p,"mouthEdgeMetres":[len(u),len(v)],"projectedFloorDepthMetres":depth,"mouthCenterToSources":{},"insideCurrentEnvelope":"Certified by equal convex weights on four assigned original rim vertices."}),
    )
}
fn opposite(s: &Source, p: &Plan, level: usize, wells: &mut [Value]) -> ResultOf<Value> {
    let faces = measure::triangles(p, s, level);
    let tree = measure::index(&faces);
    let triangles = faces.iter().map(|t| t.map(exact)).collect::<Vec<_>>();
    let (start, end) = if level == 0 { (2072, 2608) } else { (0, 2072) };
    let nearest = |point: V| {
        let (distance, mut f) = tree.hit(point);
        // Preserve the historical shared-edge choice only when the nearest distance agrees.
        if level == 1
            && point == s.cloud[1396]
            && (search::distance_squared(point, faces[459]) - distance).abs() <= 1e-12
        {
            f = 459
        }
        let near = search::closest(point, faces[f]);
        let v = search::difference(point, near);
        (dot(v, v).sqrt(), f, near)
    };
    let mut ranked = (start..end)
        .map(|i| (i, nearest(s.cloud[i])))
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    let mut selected = vec![];
    for (i, (d, f, q)) in ranked.into_iter().take(8) {
        let mm = (d * 1000.) as i64 - 1;
        surface::verify_lower(&exact(s.cloud[i]), scale(), Z::from(mm), &triangles)?;
        let k = s
            .groups
            .iter()
            .position(|g| g.contains(&i))
            .ok_or("unbound opposite vertex")?;
        selected.push(json!({"sourceVertex":i-start,"piece":s.labels[k],"pointMetres":s.cloud[i],"nearestFace":f,"closestPointMetres":q,"sampledMetres":d,"certifiedLowerMillimetres":mm}));
    }
    let scaled = triangles
        .iter()
        .map(|t| t.each_ref().map(|p| p.each_ref().map(|x| x * 4)))
        .collect::<Vec<_>>();
    for (&offset, row) in START.iter().zip(wells) {
        let point: V = serde_json::from_value(row["mouthPointMetres"].clone())?;
        let (d, f, q) = nearest(point);
        let mm = (d * 1000.) as i64 - 1;
        surface::verify_lower(&center(s, offset), scale() * 4, Z::from(mm), &scaled)?;
        row["mouthCenterToSources"][DOMAINS[level]] = json!({"metres":d,"point":point,"closestPoint":q,"face":f,"certifiedLowerMillimetres":mm});
    }
    Ok(json!(selected))
}
pub(super) fn run() -> ResultOf<()> {
    let p: Plan = serde_json::from_str(include_str!("goshawk-plan.json"))?;
    let s = load("sh008", &p)?;
    let raw = include_bytes!("../../air/sh008.json");
    check(raw, &p.topology)?;
    let pieces = s.rebuild(raw, 69)?;
    let controls: Controls = serde_json::from_str(include_str!("goshawk-controls.json"))?;
    let travel = [4., 14.]
        .into_iter()
        .flat_map(|z| [[-0.15, -1.65, z], [0.15, -1.65, z], [0., -1.35, z]])
        .collect::<Vec<_>>();
    let (gap, limiting) = least(
        pieces.iter(),
        &controls.channel,
        &travel.iter().copied().map(exact).collect::<Vec<_>>(),
        1,
        21,
    )?;
    if gap < 740 {
        return Err("forebody clearance lost".into());
    }
    let mut wells = START[..3]
        .iter()
        .map(|&i| mouths(&s, i))
        .collect::<ResultOf<Vec<_>>>()?;
    let cross = json!({"detailedVerticesToNativeCandidate":opposite(&s,&p,1,&mut wells)?,"nativeCandidateVerticesToDetailed":opposite(&s,&p,0,&mut wells)?});
    let fit = measure::fit("sh008", &p, &s, &pieces, false)?;
    let manifest: Value = serde_json::from_slice(include_bytes!(
        "../../../../../../../../assets/fleet/sh008/MANIFEST.json"
    ))?;
    let result = json!({"sourceRevision":manifest["sourceRevision"],"sourcePins":manifest["files"],"nominalPaddingMetres":RADIUS,
 "method":{"exposure":"Exact supporting facets, rounded outward by 2 cm. Hull-plane separation with a 10 nm numerical guard removes potentially occluded points. A zero count is unresolved.","samples":"Nearest Euclidean distance to each source triangle set independently. The two largest per source have exact exposed lower certificates. Samples do not certify a maximum.","upper":"Exact dyadic fan checks, fixed-point patch/triangle witnesses and outward-rounded geometric budgets cover even unsampled edge/vertex offsets and occluded piece surfaces.","mandatoryVertices":"Exact point-triangle threshold checks against every opposite-source triangle. These bound occupied source points, independent of exposed-boundary sampling."},
 "channelControl":{"minimumCertifiedClearanceMillimetres":gap,"limitingPiece":limiting,"relativeObstacleEndpointsMetres":travel},
 "wellControls":wells,"wellDecompositionPrototype":prototype(&s,&pieces,&controls)?,"mandatoryCrossSourceVertices":cross,"pieces":fit["pieces"]});
    println!("{}", report::encode(&result)?);
    Ok(())
}
