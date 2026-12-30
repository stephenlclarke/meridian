use super::*;
fn original() -> Result<Value> {
    package(&root().join("assets/fleet/sh033"))
}
#[test]
fn geometry_paint_and_original_variant() -> Result<()> {
    let p = original()?;
    let names = array(&p["provenance"]["groupNames"])?;
    assert_eq!(names.len(), 35);
    assert!(names.contains(&json!("scout-survey-spine")));
    assert!(!names.contains(&json!("left-side-window")));
    assert!(p["engineering"].is_null());
    let design = model(&fs::read(root().join("assets/fleet/sh033/resource.toml"))?)?;
    for (source, part) in [("design", "detail"), ("nativeDesign", "native")] {
        let before = &design[source];
        let after = &p[part];
        let triangles: Vec<[usize; 3]> = serde_json::from_value(after["triangles"].clone())?;
        assert_eq!(triangles.len(), array(&before["faces"])?.len());
        for (tri, old) in triangles.iter().zip(array(&before["faces"])?) {
            for (&i, j) in tri.iter().zip(array(old)?) {
                assert_eq!(after["vertices"][i], before["vertices"][index(j)?]);
                assert_eq!(after["groups"][i], after["groups"][tri[0]]);
            }
        }
    }
    assert_eq!(p["faceMaterials"], design["design"]["faceMaterials"]);
    assert_eq!(array(&p["faceMaterials"])?.len(), 5212);
    assert!(
        array(&p["faceTextures"])?
            .iter()
            .map(|v| &v["uv"])
            .eq(array(&design["design"]["faceTextures"])?
                .iter()
                .map(|v| &v["uv"]))
    );
    let recipes: Value = serde_json::from_str(include_str!("../../../../fleet.json"))?;
    verify("sh033", &recipes["sh033"], None)?;
    Ok(())
}
#[test]
fn solid_probes_and_station_crossing() -> Result<()> {
    let p = original()?;
    let f = fixtures(&p)?;
    assert_eq!(array(&f["openRoutes"])?.len(), 4);
    assert_eq!(array(&f["solidRoutes"])?.len(), 4);
    for route in array(&f["openRoutes"])? {
        assert!(num(&route["provedLowerGapMetres"])? > 0.57 && route["expectedPassed"] == true);
    }
    for route in array(&f["solidRoutes"])? {
        assert_eq!(route["expectedPassed"], false);
        for i in 0..3 {
            assert!(
                ((num(&route["start"][i])? + num(&route["end"][i])?) / 2.
                    - num(&route["supportInteriorWitness"][i])?)
                .abs()
                    < 1e-12
            )
        }
    }
    for v in array(&f["stationAperture"]["alignedProjectionMarginMetres"])? {
        assert!(num(v)? > 43.)
    }
    assert!(num(&f["stationAperture"]["offsetProjectionExcessMetres"])? > 7.);
    let c = crossing(&p)?;
    assert_eq!(
        cli::pretty(&c)?,
        fs::read(root().join(DIR).join("STATION-CONTACT.json"))?
    );
    assert_eq!(c["aligned"]["minimumSeparationMillimetres"], 43218);
    assert_eq!(c["offsetOpening"]["minimumSeparationMillimetres"], 979);
    let hit = &c["offsetLipContact"];
    assert_eq!(hit["stationFace"], 482);
    assert_eq!(hit["crossingFraction"], 0.5);
    assert_eq!(hit["expectedClear"], false);
    assert!(point(&hit["barycentrics"])?.iter().all(|&x| x > 0.));
    Ok(())
}
#[test]
fn materials_are_bound_to_archive() -> Result<()> {
    let temp = tempfile::tempdir()?;
    for name in [
        "resource.toml",
        "contract.toml",
        "native-export.json",
        "LICENSE",
    ] {
        fs::copy(
            root().join("assets/fleet/sh033").join(name),
            temp.path().join(name),
        )?;
    }
    package(temp.path())?;
    let file = temp.path().join("native-export.json");
    fs::write(&file, fs::read_to_string(&file)?.replace("SH033", "SH032"))?;
    assert!(package(temp.path()).is_err());
    Ok(())
}
fn paths(a: &Path, b: &Path, mode: &str) -> [String; 5] {
    [
        "--output".into(),
        a.to_string_lossy().into_owned(),
        "--fixtures".into(),
        b.to_string_lossy().into_owned(),
        mode.into(),
    ]
}
#[test]
fn outputs_reject_aliases_missing_and_stale_files() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().canonicalize()?;
    let (a, b) = (dir.join("first.json"), dir.join("second.json"));
    fs::write(&a, b"first")?;
    fs::write(&b, b"second")?;
    let canonical = root().join(DIR);
    for (x, y) in [
        (canonical.join(FIXTURES), b.clone()),
        (a.clone(), canonical.join(PACKAGE)),
        (a.clone(), a.clone()),
        (a.clone(), dir.join("FIRST.json")),
        (a.clone(), dir.join("notes.txt")),
        (a.clone(), dir.join("missing/test.json")),
        (dir.join("../file.json"), b.clone()),
    ] {
        for mode in ["--check", "--write"] {
            assert!(run(&paths(&x, &y, mode)).is_err())
        }
    }
    assert_eq!(fs::read(&a)?, b"first");
    assert_eq!(fs::read(&b)?, b"second");
    for (x, y) in [(&a, dir.join("missing.json")), (&b, dir.join("other.json"))] {
        for (one, two) in [(x, &y), (&y, x)] {
            assert!(cli::destinations(one, two, true).is_err())
        }
    }
    for path in [&a, &b] {
        run(&paths(&a, &b, "--write"))?;
        run(&paths(&a, &b, "--check"))?;
        assert_eq!(fs::read(&a)?, fs::read(canonical.join(PACKAGE))?);
        assert_eq!(fs::read(&b)?, fs::read(canonical.join(FIXTURES))?);
        fs::write(path, b"stale")?;
        assert!(run(&paths(&a, &b, "--check")).is_err());
        assert_eq!(fs::read(path)?, b"stale");
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn symlinks_refused_and_hard_links_detached() -> Result<()> {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir()?;
    let d = temp.path().canonicalize()?;
    let src = d.join("src.json");
    let a = d.join("a.json");
    let b = d.join("b.json");
    fs::write(&src, b"original")?;
    symlink(&src, d.join("link.json"))?;
    symlink(&d, d.join("dir"))?;
    for link in [d.join("link.json"), d.join("dir/new.json")] {
        assert!(run(&paths(&a, &link, "--write")).is_err());
        assert!(!a.exists());
    }
    fs::hard_link(&src, &a)?;
    fs::hard_link(&src, &b)?;
    run(&paths(&a, &b, "--write"))?;
    run(&paths(&a, &b, "--check"))?;
    assert_eq!(fs::read(src)?, b"original");
    Ok(())
}
