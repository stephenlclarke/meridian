use super::*;
fn decode(bytes: &[u8], points: &[P]) -> Result<Vec<Vec<P>>> {
    if !bytes.starts_with(b"MSH12PC1") || !bytes.len().is_multiple_of(4) {
        return Err("bad support header".into());
    }
    let mut words = bytes[8..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&w| u32::from_le_bytes(w) as usize);
    if words.next() != Some(47) {
        return Err("wrong support count".into());
    }
    let mut pieces = vec![];
    for _ in 0..47 {
        let count = words.next().ok_or("missing piece")?;
        let ids = words.by_ref().take(count).collect::<BTreeSet<_>>();
        if ids.len() != count || ids.last().is_none_or(|&i| i >= points.len()) {
            return Err("invalid support index".into());
        }
        pieces.push(ids.into_iter().map(|i| points[i].clone()).collect());
    }
    if words.next().is_some() {
        return Err("trailing support indices".into());
    }
    Ok(pieces)
}
pub(in crate::fleet::aperture) fn report(data: &Value) -> Result<Value> {
    let read = |k: &str| stream::pin(&root().join(k), string(&data["sourceSha256"][k])?);
    let points = stream::points(&read("assets/fleet/sh012/source.vertices")?[16..])?
        .into_iter()
        .map(exact)
        .collect::<Vec<_>>();
    let pieces = decode(&read("assets/fleet/sh012/piece-indices.bin")?, &points)?;
    let o = &data["opening"];
    let dx = q(num(&o["hullTranslationX"])?)?;
    let tri: [Point; 3] = serde_json::from_value(o["triangleMetres"].clone())?;
    let mut path = tri.map(exact).to_vec();
    path.extend(tri.map(|p| {
        let mut p = exact(p);
        p[0] -= &dx;
        p
    }));
    let [a, b] = contact::bounds(&path)?;
    let mut gaps = vec![];
    for piece in &pieces {
        let [lo, hi] = contact::bounds(piece)?;
        gaps.push(
            (0..3)
                .map(|i| (&a[i] - &hi[i]).max(&lo[i] - &b[i]))
                .max()
                .ok_or("empty piece")?,
        );
    }
    let mm = (gaps.into_iter().min().ok_or("no gap")? * Z::from(1000))
        .floor()
        .to_integer()
        .to_i64()
        .ok_or("invalid clearance")?
        - 21;
    if mm < 825 || floats(points[index(&o["rimVertex"])?].clone())? != point(&o["rimPointMetres"])?
    {
        return Err("changed opening".into());
    }
    let raw = read("assets/legacy/sh028.physics")?;
    let d = &data["station"];
    let spec = json!({"actorX":d["actorX"],"lipCentreZ":d["actorZ"],"alignedZ":d["alignedZ"],"face":d["stationFace"],"nativeGlobalVertex":d["sourceVertex"]});
    let s = station(&raw, &spec, &pieces, &points)?;
    let n = u32::from_le_bytes(raw[8..12].try_into()?) as usize;
    let f = stream::faces(&raw[16 + 24 * n..], n)?[index(&d["stationFace"])?];
    if index(&s["alignedMillimetres"])? <= 30000 {
        return Err("insufficient Sable clearance".into());
    }
    let w = &s["sourceLipWitness"];
    Ok(
        json!({"openingMillimetres":mm,"lipStartMillimetres":s["offsetStartMillimetres"],"alignedStationMillimetres":s["alignedMillimetres"],"lipIntersection":{"faceVertices":f,"metres":w["pointMetres"],"fraction":w["fraction"],"barycentric":w["barycentrics"]}}),
    )
}
