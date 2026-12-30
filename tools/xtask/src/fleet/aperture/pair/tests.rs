use super::*;
fn roots(id: &str) -> Result<(PathBuf, PathBuf, Value)> {
    let s = spec(id)?;
    Ok((
        root().join("assets/fleet").join(id),
        root().join("integration").join(string(&s["folder"])?),
        s,
    ))
}
fn replay(id: &str, z: bool) -> Result<()> {
    let (base, dir, s) = roots(id)?;
    let raw = fs::read(dir.join("CRITERIA.json"))?;
    let criteria: Value = serde_json::from_slice(&raw)?;
    for (name, v) in criteria["replayPins"].as_object().ok_or("pins")? {
        stream::pin(&root().join(name), string(v)?)?;
    }
    let files = rebuild(&base, &dir, &s, z)?;
    assert_eq!(files.len(), 9);
    publish(&files, true)?;
    let bytes = archive::document(&station::verify(&base, &dir, z)?)?;
    assert!(bytes == fs::read(dir.join("STATION-RESULT.json"))?);
    let r = model(&fs::read(base.join("resource.toml"))?)?;
    let def: Value = serde_json::from_slice(&files[7].1)?;
    assert!(def["engineering"].is_null());
    assert_eq!(def["flight"]["maxSpeed"], r["game"]["speed"]);
    assert!(crate::studio::definition::encode(&def)? == files[7].1[..files[7].1.len() - 1]);
    let mut points = vec![];
    let mut faces = vec![];
    let mut groups = vec![];
    for (k, key, j) in [("design", "detail", 4), ("nativeDesign", "native", 5)] {
        let source = &r[k];
        visuals::verify(&files[j].1, source)?;
        let mesh = Mesh::new(source, 1.)?;
        assert!(
            source["vertices"] == def[key]["vertices"] && source["faces"] == def[key]["triangles"]
        );
        let offset = points.len();
        points.extend(mesh.points);
        faces.extend(mesh.triangles.iter().map(|f| f.map(|v| v + offset)));
        groups.extend(serde_json::from_value::<Vec<u8>>(
            def[key]["groups"].clone(),
        )?);
    }
    assert!(stream::points(&files[0].1[16..])? == points);
    assert!(stream::faces(&files[1].1, points.len())? == faces);
    assert!(files[2].1 == groups);
    let w: Value = serde_json::from_slice(&files[8].1)?;
    let opens = array(&w[if z { "clearances" } else { "openings" }])?;
    let expected = if z {
        [0.029, 0.029, 0.179]
    } else {
        [0.079, 0.079, 0.179]
    };
    assert!(
        opens
            .iter()
            .map(|v| &v["conservativeNetClearanceMetres"])
            .eq(expected)
    );
    let expected = if z {
        [[169, 19], [911, 79], [1645, 137]]
    } else {
        [[168, 37], [2157, 149], [831, 79]]
    };
    let keys = if z {
        ["detailFirstHit", "nativeFirstHit"]
    } else {
        ["detailed", "archivedNative"]
    };
    assert_eq!(array(&w["contacts"])?.len(), 3);
    for (c, pair) in array(&w["contacts"])?.iter().zip(expected) {
        for (key, i) in keys.into_iter().zip(pair) {
            assert_eq!(c[key]["face"], i);
        }
    }
    let m = Mesh::new(&r["design"], 1.)?;
    let n = Mesh::new(&r["nativeDesign"], 1.)?;
    for a in array(&s["opens"])? {
        assert!(hit(&m, [point(&a["start"])?, point(&a["end"])?]).is_err());
    }
    let mut blocked = s.clone();
    blocked["opens"][0]["radiusMetres"] = json!(10.);
    assert!(witnesses(&blocked, z, &m, &n, &groups).is_err());
    let temp = tempfile::tempdir()?;
    for key in s["pins"].as_object().ok_or("pins")?.keys() {
        fs::copy(base.join(key), temp.path().join(key))?;
    }
    fs::write(temp.path().join("resource.toml"), b"changed")?;
    assert!(authenticated(temp.path(), &s, z).is_err());
    let out = temp.path().join("asset.bin");
    fs::write(&out, b"corrupt")?;
    assert!(publish(&[(out, files[0].1.clone())], true).is_err());
    Ok(())
}
#[test]
fn zebu() -> Result<()> {
    replay("sh036", true)
}
#[test]
fn serval() -> Result<()> {
    replay("sh041", false)
}
#[test]
fn exact_authored_speed() -> Result<()> {
    let check = |a: &str, b: &str, cap: i32| {
        speed(
            format!("[game]\nspeed = {a}").as_bytes(),
            format!("[performance]\nmaxSpeed = {b}\n[geometry]\nnativeFaceLimit = {cap}")
                .as_bytes(),
            true,
        )
    };
    check("43.6", "43.60", 512)?;
    for near in ["43.599999999999999999", "43.600000000000000001"] {
        for (a, b) in [(near, "43.6"), ("43.6", near), (near, near)] {
            assert!(check(a, b, 512).is_err());
        }
    }
    assert!(check("43.6", "43.6", 513).is_err());
    Ok(())
}
#[test]
fn staged_station_refusals() -> Result<()> {
    let (base, dir, _) = roots("sh036")?;
    let fixture: Value = serde_json::from_slice(&fs::read(dir.join("STATION-FIXTURE.json"))?)?;
    let points = stream::points(&fs::read(base.join("source.vertices"))?[16..])?;
    let labels = fs::read(base.join("source-piece-membership.bin"))?;
    for (field, key, value) in [
        ("offset", "actorXMetres", json!(0)),
        ("offset", "nativeLocalVertex", json!(-1)),
        ("aligned", "actorCentreZMetres", json!([163, 140])),
    ] {
        let mut s = fixture.clone();
        s[field][key] = value;
        assert!(station::calculate(&points, &labels, 1790, &s, true).is_err());
    }
    assert!(
        contact::lip(
            &[[0., 0., 0.], [1., 0., 1.], [0., 1., 0.]].map(exact),
            &exact([0., 0., 1.]),
            Q::zero(),
            [q(2.)?, q(0.)?]
        )
        .is_err()
    );
    let dir = tempfile::tempdir()?;
    let mut s = fixture;
    s["sourcePins"]["assets/legacy/sh028.physics"] = json!("0".repeat(64));
    fs::write(dir.path().join("STATION-FIXTURE.json"), encode_line(&s)?)?;
    assert!(station::verify(&base, dir.path(), true).is_err());
    Ok(())
}
#[test]
fn installed_reports_refuse_false_contacts_and_substitutions() -> Result<()> {
    for (id, z) in [("sh036", true), ("sh041", false)] {
        let (_, dir, _) = roots(id)?;
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let d = read(studio::file(z))?;
        let w = read("CONTACT-WITNESSES.json")?;
        let mut support = vec![];
        for i in 0..if z { 24 } else { 23 } {
            let mut pts = vec![];
            for k in ["detail", "native"] {
                for (p, g) in array(&d[k]["vertices"])?
                    .iter()
                    .zip(array(&d[k]["groups"])?)
                {
                    if *g == i {
                        pts.push(p)
                    }
                }
            }
            support.push(json!({"id":i,"points":pts,"roundingMetres":0.02}));
        }
        let opens: Vec<_> = array(&d["clearances"])?
            .iter()
            .map(|v| json!({"name":v["name"],"passed":true}))
            .collect();
        let positive =
            json!({"valid":true,"supportGroups":support,"diagnostics":[],"clearances":opens});
        let mut bad = positive.clone();
        bad["valid"] = json!(false);
        for row in array(&w["contacts"])? {
            let name = string(&row["route"]["name"])?;
            bad["clearances"]
                .as_array_mut()
                .ok_or("routes")?
                .push(json!({"name":name,"passed":false}));
            bad["diagnostics"]
                .as_array_mut()
                .ok_or("errors")?
                .push(json!({"message":format!("Clearance {name} is blocked or indeterminate")}));
        }
        studio::verify(&d, &w, &positive, &bad, z)?;
        bad["clearances"][opens.len()]["passed"] = json!(true);
        assert!(studio::verify(&d, &w, &positive, &bad, z).is_err());
        bad["clearances"][opens.len()]["passed"] = json!(false);
        bad["supportGroups"][0]["points"][0][0] = json!(900.);
        assert!(studio::verify(&d, &w, &positive, &bad, z).is_err());
    }
    Ok(())
}
