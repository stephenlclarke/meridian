use super::*;
fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
#[test]
fn exact_meshes_and_package() -> Result<()> {
    run(&["--check".into()])?;
    let m = read(&base().join("SOURCE-GEOMETRY.json"))?;
    assert_eq!(m["metresPerSourceUnitExact"], "6000/611");
    assert_eq!(m["originalNative"]["faces"], 3016);
    assert_eq!(m["studioNativeProxy"]["faces"], 512);
    assert_eq!(m["studioNativeProxy"]["vertices"], 272);
    let stream = fs::read(base().join("source.vertices"))?;
    assert_eq!(&stream[..8], b"MSH037V1");
    assert_eq!(
        stream[8..20],
        [5132u32, 1812, 272].map(u32::to_le_bytes).concat()
    );
    let b = &m["detail"]["bounds"];
    assert!((num(&b[1][2])? - num(&b[0][2])? - 30.).abs() < 1e-10);
    Ok(())
}
#[test]
fn ordered_visuals() -> Result<()> {
    let (r, _) = original(&base(), &plan()?)?;
    for (lod, name, count) in [
        ("design", "visual.bin", 8272),
        ("nativeDesign", "original-native-visual.bin", 3016),
    ] {
        let mut source = r[lod].clone();
        source["vertices"] = json!(Mesh::new(&source, SCALE)?.points);
        source["faceTextures"] = json!(vec![json!({"texture":-1,"uv":[[0,0],[0,0],[0,0]]}); count]);
        let data = fs::read(base().join(name))?;
        stream::header(&data, "VUL1VIZ1", [3 * count, 56])?;
        assert_eq!(visuals::verify(&data, &source)?, [0, 0, 0, count]);
    }
    Ok(())
}
#[test]
fn preserve_before_replacing_outputs() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    for k in plan()?["pins"]
        .as_object()
        .ok_or("missing pins")?
        .keys()
        .map(String::as_str)
        .chain(["native-proxy.json"])
    {
        fs::copy(base().join(k), dir.join(k))?;
    }
    let mut flags = vec!["--assets".into(), dir.display().to_string()];
    let first = dir.join("source.vertices");
    fs::write(&first, b"previous")?;
    let bad = dir.join("visual.bin");
    fs::create_dir(&bad)?;
    assert!(run(&flags).is_err());
    assert_eq!(fs::read(&first)?, b"previous");
    fs::remove_dir(&bad)?;
    run(&flags)?;
    flags.push("--check".into());
    run(&flags)?;
    fs::write(&bad, b"bad")?;
    assert!(run(&flags).is_err());
    fs::write(dir.join("resource.toml"), b"bad")?;
    assert!(original(&dir, &plan()?).is_err());
    Ok(())
}
#[test]
fn exact_binary_engineering() -> Result<()> {
    let (_, e) = original(&base(), &plan()?)?;
    for k in ["metresPerSourceUnit", "targetDetailedLengthMetres"] {
        let mut v = e.clone();
        v[k] = json!(num(&e[k])?.next_up());
        assert!(engineering(&v).is_err());
    }
    Ok(())
}
#[test]
fn destination_rules() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let dst = dir.join("test.json");
    assert_eq!(output(&dst)?, dst);
    output(&folder().join("VULTURE-MK-I-STUDIO.json"))?;
    for f in [
        folder().join("FIXTURES.json"),
        dir.join("test.txt"),
        dir.join("../test.json"),
        dir.join("absent/test.json"),
    ] {
        assert!(output(&f).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dir, dir.join("link"))?;
        std::os::unix::fs::symlink(&dst, dir.join("link.json"))?;
        assert!(output(&dir.join("link.json")).is_err());
        assert!(output(&dir.join("link/test.json")).is_err());
    }
    Ok(())
}
#[test]
fn replace_hard_link_and_reject_stale() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let src = dir.join("a.json");
    let dest = dir.join("b.json");
    fs::write(&src, b"old")?;
    fs::hard_link(&src, &dest)?;
    let mut args = vec!["--output".into(), dest.display().to_string()];
    run(&args)?;
    assert_eq!(fs::read(&src)?, b"old");
    assert_eq!(
        fs::read(&dest)?,
        fs::read(folder().join("VULTURE-MK-I-STUDIO.json"))?
    );
    args.push("--check".into());
    run(&args)?;
    fs::write(&dest, b"stale")?;
    assert!(run(&args).is_err());
    Ok(())
}
#[test]
fn shrink_or_open_proxy() -> Result<()> {
    let p = plan()?;
    let (r, _) = original(&base(), &p)?;
    let d = Mesh::new(&r["design"], SCALE)?;
    let n = Mesh::new(&r["nativeDesign"], SCALE)?;
    let a = groups(&d, &p, "detail", [248, 78, 188, 252])?;
    let b = groups(&n, &p, "native", [75, 34, 63, 79])?;
    let v = read(&base().join("native-proxy.json"))?;
    let mut low = Mesh::new(&v, SCALE)?;
    for (pt, g) in low.points.iter_mut().zip(array(&v["groups"])?) {
        if g == 0 {
            *pt = pt.map(|x| x * 0.9)
        }
    }
    assert!(certify(&low, [(&d, &a), (&n, &b)], &p).is_err());
    let mut low = Mesh::new(&v, SCALE)?;
    low.triangles.pop();
    assert!(certify(&low, [(&d, &a), (&n, &b)], &p).is_err());
    Ok(())
}
#[test]
fn motion_and_joints() -> Result<()> {
    let r = compute("sh037")?;
    assert_eq!(
        document(&r)?,
        fs::read(folder().join("CONTACT-RESULT.json"))?
    );
    assert_eq!(
        r["clearanceMillimetres"]
            .as_object()
            .ok_or("missing gaps")?
            .values()
            .map(index)
            .collect::<Result<Vec<_>>>()?,
        [243, 180, 953, 243, 180, 953]
    );
    assert_eq!(r["alignedMillimetres"], 44572);
    assert_eq!(r["offsetStartMillimetres"], 978);
    assert!((num(&r["sourceLipWitness"]["fraction"])? - 0.5).abs() < 1e-8);
    for row in array(&r["originalGlazingBacking"])? {
        for v in array(&row["recessMetres"])? {
            assert!((0.225..=0.264).contains(&num(v)?));
        }
    }
    for joint in array(&r["originalJoints"])? {
        assert_eq!(joint["sourceFaceHitCountsAboveBelow"], json!(([[1, 1]; 4])))
    }
    Ok(())
}
#[test]
fn authored_studio_and_sweeps() -> Result<()> {
    let (r, e) = original(&base(), &plan()?)?;
    let proxy = read(&base().join("native-proxy.json"))?;
    let c = read(&folder().join("CRITERIA.json"))?;
    let s: Value = serde_json::from_slice(&stream::pin(
        &folder().join("VULTURE-MK-I-STUDIO.json"),
        string(&c["hullStudio"]["sha256"])?,
    )?)?;
    for k in ["vertices", "triangles", "groups"] {
        assert_eq!(s["native"][k], proxy[k]);
    }
    assert_eq!(s["detail"]["vertices"], r["design"]["vertices"]);
    assert_eq!(s["detail"]["triangles"], r["design"]["faces"]);
    assert_eq!(
        s["detail"]["groups"],
        json!(&fs::read(base().join("source-piece-membership.bin"))?[..5132])
    );
    assert_eq!(s["faceMaterials"], r["design"]["faceMaterials"]);
    assert_eq!(s["engineering"]["massKg"], 51330);
    assert_eq!(s["engineering"]["centerOfMass"], e["centreOfMassMetres"]);
    assert_eq!(
        s["engineering"]["inertia"],
        json!(
            array(&e["inertiaAboutCentreOfMassKgM2"])?
                .chunks(3)
                .collect::<Vec<_>>()
        )
    );
    assert_eq!(s["flight"]["maxSpeed"], 58.3);
    let f = read(&folder().join("FIXTURES.json"))?;
    assert_eq!(array(&s["clearances"])?.len(), 6);
    for (a, b) in array(&s["clearances"])?.iter().zip(array(&f["routes"])?) {
        assert_eq!(a["name"], b["name"]);
        assert_eq!(a["radiusMetres"], 0.1);
        for x in sub(
            sub(point(&a["start"])?, point(&a["end"])?),
            point(&b["travel"])?,
        ) {
            assert!(x.abs() < 1e-10);
        }
    }
    Ok(())
}
#[test]
fn provenance() -> Result<()> {
    let c = read(&folder().join("CRITERIA.json"))?;
    let r = &c["independentReplay"];
    for (dir, items) in [
        (root(), &r["tools"]),
        (root(), &r["fixtures"]),
        (folder(), &c["air"]["reports"]),
    ] {
        for (file, h) in items.as_object().ok_or("missing pins")? {
            stream::pin(&dir.join(file), string(h)?)?;
        }
    }
    let fit = read(&folder().join("DETERMINISTIC-SURFACE-FIT.json"))?;
    let diff = read(&folder().join("DETERMINISTIC-ORIGINAL-DIFFERENCE.json"))?;
    for (k, a, b, d) in [
        ("detailed", 931, 986, 146),
        ("originalNative", 941, 1030, 323),
    ] {
        let s = &fit["summary"][k];
        assert_eq!(s["largestSample"]["certifiedLowerMillimetres"], a);
        assert_eq!(s["fullUpperMillimetres"], b);
        assert_eq!(diff[k]["strictLowerMillimetres"], d);
    }
    Ok(())
}
