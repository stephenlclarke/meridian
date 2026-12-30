use super::*;
fn base(id: &str) -> PathBuf {
    root().join("assets/fleet").join(id)
}
fn dir(id: &str) -> PathBuf {
    root().join("integration").join(if id == "sh013" {
        "sh013-buffalo"
    } else {
        "sh014-buffalo-mk2"
    })
}
fn regenerate(id: &str) -> Result<()> {
    publish(&rebuild(id, &base(id))?, true)
}
fn changed(id: &str) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().canonicalize()?;
    let spec: Value = serde_json::from_str(include_str!("pins.json"))?;
    for name in spec[id].as_object().ok_or("pins")?.keys() {
        fs::copy(base(id).join(name), path.join(name))?;
    }
    let mut flags = vec!["--assets".to_owned(), path.display().to_string()];
    run(id, &flags)?;
    flags.push("--check".into());
    run(id, &flags)?;
    fs::write(path.join("source-piece-membership.bin"), b"changed")?;
    assert!(run(id, &flags).is_err());
    fs::copy(
        path.join("pre-correction-native-export.json"),
        path.join("resource.toml"),
    )?;
    assert!(rebuild(id, &path).is_err());
    Ok(())
}
fn visual(id: &str) -> Result<()> {
    let s = model(&fs::read(base(id).join("resource.toml"))?)?;
    let criteria: Value = serde_json::from_slice(&fs::read(dir(id).join("CRITERIA.json"))?)?;
    let mut names = BTreeSet::new();
    for (path, h) in criteria["originalTextures"]
        .as_object()
        .ok_or("texture map")?
    {
        names.insert(
            Path::new(path)
                .file_stem()
                .and_then(|p| p.to_str())
                .ok_or("map name")?,
        );
        assert_eq!(
            stream::pin(&root().join(path), string(&h["sha256"])?)?.len(),
            index(&h["bytes"])?
        );
    }
    assert_eq!(names, BTreeSet::from(MAPS));
    for (lod, file, want) in [
        ("design", "visual.bin", [1356, 0, 2104]),
        ("nativeDesign", "native-visual.bin", [264, 0, 236]),
    ] {
        if id == "sh013" && lod == "nativeDesign" {
            continue;
        }
        let raw = fs::read(base(id).join(file))?;
        stream::header(
            &raw,
            if id == "sh013" {
                "BUFLVIZ1"
            } else {
                "BM2LVIZ1"
            },
            [want.iter().sum::<usize>() * 3, 56],
        )?;
        assert_eq!(
            visuals::verify(&raw, &s[lod])?,
            [want[0], want[1], want[2], 0]
        );
    }
    Ok(())
}
fn fixtures(id: &str) -> Result<()> {
    let v = compute(id)?;
    assert_eq!(
        document(&v)?,
        fs::read(dir(id).join("CONTACT-RESULT.json"))?
    );
    let (gaps, mm) = if id == "sh013" {
        ([1652, 1655], 26949)
    } else {
        ([2211, 2205], 11847)
    };
    assert_eq!(v["corridorClearanceMillimetres"], json!(gaps));
    assert_eq!(v["alignedClearanceMillimetres"], mm);
    assert!((num(&v["sourceLipWitness"]["fraction"])? - 0.5).abs() < 5e-15);
    assert_eq!(v["plinth"]["certifiedInteriorDeckJointCubeSideMetres"], 0.5);
    Ok(())
}
#[test]
fn provenance() -> Result<()> {
    for id in ["sh013", "sh014"] {
        let c: Value = serde_json::from_slice(&fs::read(dir(id).join("CRITERIA.json"))?)?;
        let drivers = &c["independentReplay"]["committedTools"];
        for (file, h) in drivers.as_object().ok_or("drivers")? {
            stream::pin(&root().join(file), string(h)?)?;
        }
        assert_eq!(
            c["independentReplay"]["airSharedHelperSha256"],
            drivers["crates/meridian-geometry/src/bin/hull-measure/onager/audit/air/measure.rs"]
        );
        for (name, h) in c["air"]["reports"].as_object().ok_or("reports")? {
            stream::pin(&dir(id).join(name), string(h)?)?;
        }
    }
    Ok(())
}
#[test]
fn strict_interior_and_full_sweep() -> Result<()> {
    let t = [[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]].map(exact);
    assert!(contact::lip(&t, &exact([0., 1., 0.]), q(3.)?, [q(1.)?, q(-1.)?]).is_err());
    let pts = [[0, 0, 0], [1, 1, 1]].map(|v| v.map(Z::from));
    let mut obstacle = [[2, 0, 0], [4, 0, 0]].map(|v| v.map(Z::from));
    let gap = |obs: &[_]| contact::clearance(&pts, obs, &[1, 0, 0].map(Z::from), &Z::from(1));
    assert_eq!(gap(&obstacle)?, Z::from(979));
    obstacle[1][0] = Z::from(1);
    assert!(gap(&obstacle).is_err());
    Ok(())
}
macro_rules! cases {
    ($id:ident) => {
        mod $id {
            use super::*;
            const ID: &str = stringify!($id);
            #[test]
            fn source_bytes() -> Result<()> {
                regenerate(ID)
            }
            #[test]
            fn all_visual_corners() -> Result<()> {
                visual(ID)
            }
            #[test]
            fn changed_inputs() -> Result<()> {
                changed(ID)
            }
            #[test]
            fn joint_and_station() -> Result<()> {
                fixtures(ID)
            }
        }
    };
}
cases!(sh013);
cases!(sh014);
