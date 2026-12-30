use super::*;
use crate::{contact, station_fit::mesh};
use num_bigint::BigInt;
type Box3 = [[BigInt; 2]; 3];
const STATION: &str = "cd54d30cab638f6b33feacf1fa78c9136f8ce346e8cc6133259bfc0472c259d5";
fn q(x: f64) -> Rational {
    Rational::from_float(x).unwrap_or_default()
}
fn real(x: &Rational) -> Result<f64> {
    x.to_f64().ok_or("out of range".into())
}
fn floats([x, y, z]: &contact::Point) -> Result<Point> {
    Ok([real(x)?, real(y)?, real(z)?])
}
pub(in crate::fleet) fn sweep(
    pieces: &BTreeMap<u8, Box3>,
    station: &[Box3],
    scale: &BigInt,
    x: f64,
    [start, end]: [i32; 2],
) -> Result<Value> {
    let x = (&q(x) * scale).to_integer();
    let mut best = None;
    for (&id, [[a, b], y, [c, d]]) in pieces {
        let swept = [
            [&x - b, &x - a],
            y.clone(),
            [scale * end - d, scale * start - c],
        ];
        for (j, face) in station.iter().enumerate() {
            let gap = swept
                .iter()
                .zip(face)
                .map(|([lo, hi], [u, v])| (u - hi).max(lo - v))
                .max()
                .ok_or("empty face")?;
            let row = (gap, id, j);
            if best.as_ref().is_none_or(|prev| &row < prev) {
                best = Some(row)
            }
        }
    }
    let (gap, id, j) = best.ok_or("no support boxes")?;
    let mm = Rational::new(gap * 1000, scale.clone())
        .floor()
        .to_integer()
        .to_i64()
        .ok_or("invalid gap")?
        - 21;
    if mm <= 0 {
        return Err("uncertified SH028 clearance".into());
    }
    Ok(json!({"netMillimetres":mm,"limitingPiece":id,"limitingStationFace":j}))
}
pub(super) fn verify(base: &Path) -> Result<Value> {
    let manifest = parse(&mesh::pin(
        &base.join("SOURCE-GEOMETRY.json"),
        "5c98a65f9a7a21ed571ed58a6fe7900681fdbc0bfb23c04bcc2fa4ce274f8020",
    )?)?;
    let read = |name: &str| -> Result<Vec<u8>> {
        let h = &manifest["provenance"]["derivedHashes"][name];
        let blob = mesh::pin(&base.join(name), string(&h["sha256"])?)?;
        if blob.len() != index(&h["bytes"])? {
            return Err("station input size".into());
        }
        Ok(blob)
    };
    let src = read("source.vertices")?;
    mesh::header(&src, "MSH039V1", [5132, 1812])?;
    let points = mesh::points(&src[16..])?;
    let groups = read("source-piece-membership.bin")?;
    if groups.len() != 6944 || points.len() != 6944 {
        return Err("wrong point count".into());
    }
    let candidate = parse(&read("DERIVED-NATIVE.json")?)?;
    let selected: Vec<usize> = serde_json::from_value(candidate["sourceVertexIndices"].clone())?;
    let slots: Vec<u8> = serde_json::from_value(candidate["groups"].clone())?;
    if slots.len() != selected.len() || selected.iter().any(|&i| i >= 1812) {
        return Err("invalid support membership".into());
    }
    let raw = mesh::pin(&root().join("assets/legacy/sh028.physics"), STATION)?;
    mesh::header(&raw, "MPHYS001", [272, 488])?;
    let verts = mesh::points(&raw[16..6544])?;
    let faces = mesh::faces(&raw[6544..], 272)?
        .into_iter()
        .map(|f| f.map(|i| verts[i]))
        .collect::<Vec<_>>();
    if faces.len() != 488 {
        return Err("wrong station face count".into());
    }
    let [lo, hi] = bounds(faces[480..].as_flattened())[2];
    let [min, max] = bounds(&points)[2];
    let guard = Rational::new(21.into(), 1000.into());
    let lead = q(152.) - q(max) - &guard;
    let rear = q(117.) - q(min) + guard;
    if lead <= q(hi) || rear >= q(lo) {
        return Err("lip band not traversed".into());
    }
    // Integer coordinates on one common binary64 lattice preserve tied gaps exactly.
    let scale = points
        .iter()
        .chain(&verts)
        .flatten()
        .chain([&72.6])
        .map(|&v| q(v).denom().clone())
        .max()
        .ok_or("empty mesh")?;
    let bbox = |p: &[Point]| bounds(p).map(|v| v.map(|u| (q(u) * &scale).to_integer()));
    let station = faces.iter().map(|p| bbox(p)).collect::<Vec<_>>();
    let mut unions = json!({});
    for key in ["original", "candidate"] {
        let mut pieces = BTreeMap::<u8, Vec<Point>>::new();
        for i in 0..if key == "original" { 6944 } else { 5132 } {
            pieces.entry(groups[i]).or_default().push(points[i]);
        }
        if key == "candidate" {
            for (&i, &g) in selected.iter().zip(&slots) {
                pieces.entry(g).or_default().push(points[5132 + i]);
            }
        }
        let boxes = pieces.into_iter().map(|(k, v)| (k, bbox(&v))).collect();
        unions[key] = json!({"aligned":sweep(&boxes,&station,&scale,0.,[152,117])?,"offsetStart":sweep(&boxes,&station,&scale,72.6,[152,152])?});
    }
    let derived = selected
        .iter()
        .position(|&i| i == 120)
        .ok_or("missing native witness")?;
    let (t, p, w) = contact::lip(
        &faces[482].map(|v| v.map(q)),
        &points[5132 + 120].map(q),
        q(72.6),
        [q(152.), q(149.5)],
    )?;
    Ok(
        json!({"hull":"SH039","station":"SH028","stationSha256":STATION,"method":"Exact binary64 rational fixed yaw half-turn swept support boxes; 20mm rounding plus 1mm guard; retained original native vertex crosses actual station face interior.","alignedActorCentreZMetres":[152,117],"guardedLeadingTrailingEdgesMetres":[real(&lead)?,real(&rear)?],"lipBandZMetres":[lo,hi],"offsetActorXMetres":72.6,"offsetActorCentreZMetres":[152,149.5],"unions":unions,"lipCrossing":{"archivedNativeVertex":120,"derivedNativeVertex":derived,"stationFace":482,"fraction":real(&t)?,"actorCentreZMetres":real(&(q(152.)-&t*q(2.5)))?,"pointMetres":floats(&p)?,"barycentrics":floats(&w)?}}),
    )
}
