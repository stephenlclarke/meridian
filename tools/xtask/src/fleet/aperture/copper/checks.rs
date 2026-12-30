use super::*;
fn report(doc: &Value, bytes: &[u8]) -> Result<Value> {
    let mut groups = vec![vec![]; 522];
    for lod in ["detail", "native"] {
        let m = Mesh::new(&doc[lod], SCALE)?;
        for (pt, k) in m.points.into_iter().zip(array(&m.source["groups"])?) {
            groups
                .get_mut(index(k)?)
                .ok_or("bad support id")?
                .push(exact(pt))
        }
    }
    let boxes = groups
        .iter()
        .map(|g| contact::bounds(g))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut routes = doc["clearances"].clone();
    for r in routes.as_array_mut().ok_or("missing clearances")? {
        let bounds = contact::bounds(&[exact(point(&r["start"])?), exact(point(&r["end"])?)])?;
        let gap = boxes
            .iter()
            .map(|b| newt::gap(b, &bounds))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .min()
            .ok_or("no supports")?
            - Q::new(12.into(), 100.into());
        if !gap.is_positive() {
            return Err("no open path".into());
        }
        r["lowerBoundMetres"] = json!(real(gap)?);
    }
    let names = array(&doc["provenance"]["groupNames"])?;
    let mut solid = vec![];
    for name in ["part-000-0", "part-001-0", "part-078-0", "part-326-0"] {
        let g = &groups[names.iter().position(|n| n == name).ok_or("missing part")?];
        let [x, y, z] = floats(from_fn(|i| {
            g.iter().map(|v| &v[i]).sum::<Q>() / Z::from(g.len())
        }))?;
        solid.push(json!({"name":name,"start":[x-1.,y,z],"end":[x+1.,y,z],"radiusMetres":0.1}));
    }
    let station_mesh = stream::pin(&root().join("assets/legacy/sh028.physics"), newt::STATION)?;
    stream::header(&station_mesh, "MPHYS001", [272, 488])?;
    let (data, indices) = station_mesh[16..].split_at(24 * 272);
    let points = stream::points(data)?;
    let face = stream::faces(indices, 272)?[482];
    let v = array(&doc["native"]["vertices"])?
        .iter()
        .position(|v| point(v).is_ok_and(|p| p == [0., -0.112, 1.45]))
        .ok_or("absent lip control")?;
    let pt = point(&doc["native"]["vertices"][v])?.map(|x| x * SCALE);
    let z = points[face[0]][2] + pt[2];
    let x = 69.5;
    let dock = json!({"actorX":x,"alignedZ":[137.32,135.32],"lipCentreZ":[z+1.,z-1.],"face":482,"nativeGlobalVertex":0});
    let result = station(&station_mesh, &dock, &groups, &[exact(pt)])?;
    let hit = &result["sourceLipWitness"];
    if index(&result["alignedMillimetres"])? <= 30000 {
        return Err("insufficient station separation".into());
    }
    Ok(
        json!({"hull":"SH038","candidateSHA256":sha(bytes),"openRoutes":routes,"solidRoutes":solid,
        "station":{"stationSHA256":newt::STATION,"aligned":{"actorX":0,"actorZ":dock["alignedZ"],"minimumSeparationMillimetres":result["alignedMillimetres"]},
        "offsetOpening":{"actorX":x,"actorZ":z+1.,"minimumSeparationMillimetres":result["offsetStartMillimetres"]},
        "offsetContact":{"actorX":x,"actorZ":dock["lipCentreZ"],"face":482,"nativeVertex":v,"pointMetres":floats(exact(pt))?,"crossingFraction":hit["fraction"],"barycentrics":hit["barycentrics"],"stationPointMetres":hit["pointMetres"]},
        "scope":"Exact separation of all rounded support AABBs and 488 original station triangles; exact vertex lip crossing. No runtime game admission."}}),
    )
}
fn validate(tool: &Path, doc: &Value, status: i32) -> Result<Value> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("package.json");
    let out = dir.path().join("report.json");
    fs::write(&input, prepare::encode_line(doc)?)?;
    if newt::validator::invoke(tool, &input, &out)? != status {
        return Err("unexpected validator exit".into());
    }
    let v: Value = serde_json::from_slice(&fs::read(out)?)?;
    if v["valid"] != (status == 0) {
        return Err("wrong validator verdict".into());
    }
    Ok(v)
}
pub(super) fn verify(
    original: &Value,
    candidate: &Value,
    a: &[u8],
    b: &[u8],
    tool: Option<&Path>,
) -> Result<()> {
    let dir = folder();
    let refusal: Value = serde_json::from_slice(&stream::pin(
        &dir.join("ORIGINAL-REFUSAL.json"),
        "f1d8a706a349cd083b7df269a8eaa93385b4546f6237752a0aebb8ce9e68d091",
    )?)?;
    if refusal["packageSHA256"] != sha(a)
        || refusal["exitCode"] != 1
        || refusal["report"]["valid"] != false
        || !string(&refusal["report"]["diagnostics"][0]["message"])?.contains("face limit 512")
    {
        return Err("missing original refusal".into());
    }
    let raw = stream::pin(
        &dir.join("CONTACT-RESULT.json"),
        "2d0a4644067b5eed82952dd5e51dbbda463f63513a11d0b7c35d054a1b16371e",
    )?;
    let expected: Value = serde_json::from_slice(&raw)?;
    let mut measured = report(candidate, b)?;
    measured["validator"] = expected["validator"].clone();
    if archive::document(&measured)? != raw {
        return Err("changed SH038 contact report".into());
    }
    let Some(tool) = tool else { return Ok(()) };
    let actual = validate(tool, original, 1)?;
    if actual["diagnostics"] != refusal["report"]["diagnostics"] {
        return Err("changed archive diagnostic".into());
    }
    for (i, case) in array(&expected["validator"]["cases"])?.iter().enumerate() {
        let mut doc = candidate.clone();
        if i != 0 {
            doc["clearances"] = json!([measured["solidRoutes"][i - 1]]);
        }
        let got = validate(tool, &doc, i32::from(i != 0))?;
        if got["clearances"] != case["clearances"] || got["diagnostics"] != case["diagnostics"] {
            return Err("wrong clearance verdict".into());
        }
    }
    println!(
        "Verified SH038 archive refusal, open routes and four blocked controls using validator {}",
        sha(&fs::read(tool)?)
    );
    Ok(())
}
