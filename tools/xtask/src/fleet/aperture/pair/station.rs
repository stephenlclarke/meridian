use super::*;
use prepare::early::vulture::station::sweep;
const PIN: &str = "cd54d30cab638f6b33feacf1fa78c9136f8ce346e8cc6133259bfc0472c259d5";
pub(super) fn verify(base: &Path, dir: &Path, z: bool) -> Result<Value> {
    let (fixture, counts) = if z {
        let fixture: Value = serde_json::from_slice(&fs::read(dir.join("STATION-FIXTURE.json"))?)?;
        for name in [
            "assets/legacy/sh028.physics",
            "assets/fleet/sh036/source.vertices",
            "assets/fleet/sh036/source-piece-membership.bin",
        ] {
            stream::pin(&root().join(name), string(&fixture["sourcePins"][name])?)?;
        }
        (fixture, [1790, 114])
    } else {
        let manifest: Value = serde_json::from_slice(&stream::pin(
            &base.join("SOURCE-GEOMETRY.json"),
            "a953baee13f80d97e490b609650d548b03751a4fdb0468020b6f0b2df4623dc9",
        )?)?;
        for k in ["source.vertices", "source-piece-membership.bin"] {
            let h = &manifest["provenance"]["derivedHashes"][k];
            ensure(
                stream::pin(&base.join(k), string(&h["sha256"])?)?.len() == index(&h["bytes"])?,
                "manifest size",
            )?;
        }
        (
            json!({"station":"SH028","guardMillimetres":21,"yawHalfTurn":true,"aligned":{"actorCentreZMetres":[150,116],"actorXMetres":0},"offset":{"actorCentreZMetres":[150,147],"actorXMetres":69.9,"stationFace":482,"nativeLocalVertex":26}}),
            [2172, 128],
        )
    };
    let source = fs::read(base.join("source.vertices"))?;
    stream::header(&source, if z { "MSH036V1" } else { "MSH041V1" }, counts)?;
    let pts = stream::points(&source[16..])?;
    let labels = fs::read(base.join("source-piece-membership.bin"))?;
    ensure(
        pts.len() == counts.iter().sum::<usize>()
            && labels.len() == pts.len()
            && labels.iter().copied().collect::<BTreeSet<_>>()
                == (0..if z { 24 } else { 23 }).collect(),
        "support inventory",
    )?;
    calculate(&pts, &labels, counts[0], &fixture, z)
}
pub(super) fn calculate(
    pts: &[Point],
    labels: &[u8],
    detail: usize,
    s: &Value,
    z: bool,
) -> Result<Value> {
    ensure(
        s["station"] == "SH028"
            && s["yawHalfTurn"] == true
            && s["guardMillimetres"] == 21
            && s["aligned"]["actorXMetres"] == 0,
        "station pose",
    )?;
    let raw = stream::pin(&root().join("assets/legacy/sh028.physics"), PIN)?;
    stream::header(&raw, "MPHYS001", [272, 488])?;
    let vertices = stream::points(&raw[16..6544])?;
    let faces = stream::faces(&raw[6544..], 272)?
        .into_iter()
        .map(|t| t.map(|j| vertices[j]))
        .collect::<Vec<_>>();
    ensure(faces.len() == 488, "station inventory")?;
    let [lo, hi] = bounds(faces[480..].as_flattened()).map(|p| p[2]);
    let [min, max] = bounds(pts).map(|p| p[2]);
    let aligned: [i32; 2] = serde_json::from_value(s["aligned"]["actorCentreZMetres"].clone())?;
    let offset = &s["offset"];
    let travel: [i32; 2] = serde_json::from_value(offset["actorCentreZMetres"].clone())?;
    let x = num(&offset["actorXMetres"])?;
    let guard = Q::new(21.into(), 1000.into());
    let lead = q(aligned[0] as f64)? - q(max)? - &guard;
    let tail = q(aligned[1] as f64)? - q(min)? + guard;
    ensure(lead > q(hi)? && tail < q(lo)?, "incomplete lip traversal")?;
    let scale = pts
        .iter()
        .chain(&vertices)
        .flatten()
        .chain([&x])
        .map(|&v| q(v).map(|a| a.denom().clone()))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .max()
        .ok_or("empty lattice")?;
    let bbox = |v: &[Point]| {
        let [a, b] = bounds(v).map(|p| contact::integer(&exact(p), &scale));
        from_fn(|i| [a[i].clone(), b[i].clone()])
    };
    let station = faces.iter().map(|t| bbox(t)).collect::<Vec<_>>();
    let mut pieces = BTreeMap::<u8, Vec<Point>>::new();
    for (&g, &p) in labels.iter().zip(pts) {
        pieces.entry(g).or_default().push(p);
    }
    let groups = pieces.iter().map(|(&i, p)| (i, bbox(p))).collect();
    let resolve = |x, range| -> Result<Value> {
        let v = sweep(&groups, &station, &scale, x, range)?;
        Ok(if z {
            v
        } else {
            json!({"netMillimetres":v["netMillimetres"],"limitingSupport":v["limitingPiece"],"limitingStationFace":v["limitingStationFace"]})
        })
    };
    let mut clear = resolve(0., aligned)?;
    let start = resolve(x, [travel[0]; 2])?;
    let local = index(&offset["nativeLocalVertex"])?;
    let face = index(&offset["stationFace"])?;
    ensure(
        local < pts.len() - detail && face < faces.len(),
        "invalid lip witness",
    )?;
    let [a, b] = travel.map(|x| Q::from_integer(x.into()));
    let (t, p, w) = contact::lip(
        &faces[face].map(exact),
        &exact(pts[detail + local]),
        q(x)?,
        [a.clone(), b.clone()],
    )?;
    let mut cross = json!({"nativeLocalVertex":local,"nativeGlobalVertex":detail+local,"stationFace":face,"fraction":real(t.clone())?,"actorCentreZMetres":real(&a+t*(b-&a))?,"pointMetres":floats(p)?,"barycentrics":floats(w)?});
    if !z {
        let weights = cross
            .as_object_mut()
            .ok_or("crossing")?
            .shift_remove("barycentrics")
            .ok_or("weights")?;
        cross["barycentric"] = weights;
    }
    if z {
        clear["stationLipZMetres"] = json!([lo, hi]);
        clear["guardedFirstLeadingEdgeZMetres"] = json!(real(lead)?);
        clear["guardedLastTrailingEdgeZMetres"] = json!(real(tail)?);
        Ok(
            json!({"hull":"SH036","station":"SH028","method":"Exact original binary64 rational AABB separating axes for full translation; rounded supports plus 1 mm guard. Exact half-turn native vertex intersection with station lip triangle interior.","aligned":clear,"offsetStart":start,"nativeLipCrossing":cross}),
        )
    } else {
        Ok(
            json!({"hull":"SH041","station":"SH028","stationSha256":PIN,"method":"Exact original binary64 rational fixed half-turn swept-support boxes, with 20 mm rounding and 1 mm guard; actual native vertex crosses original station triangle interior.","alignedActorCentreZMetres":aligned,"guardedLeadingTrailingEdgesMetres":[real(lead)?,real(tail)?],"lipBandZMetres":[lo,hi],"aligned":clear,"offsetActorXMetres":x,"offsetActorCentreZMetres":travel,"offsetStart":start,"nativeLipCrossing":cross}),
        )
    }
}
