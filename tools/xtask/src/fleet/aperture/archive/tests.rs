use super::*;
fn base(id: &str) -> PathBuf {
    root().join("assets/fleet").join(id)
}
fn dir(id: &str) -> PathBuf {
    root().join("integration").join(if id == "sh018" {
        "sh018-onager"
    } else if id == "sh023" {
        "sh023-peregrine-mk3"
    } else if id == "sh016" {
        "sh016-mole-miner"
    } else {
        "sh020-crow-prototype"
    })
}
fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn products(id: &str) -> Result<()> {
    run(id, &["--check".into()])?;
    let manifest = read(&base(id).join("SOURCE-GEOMETRY.json"))?;
    let (ratio, faces) = if id == "sh023" {
        ("250000/19057", 512)
    } else if id == "sh016" {
        ("11500/687", 1100)
    } else {
        ("20000/2533", 952)
    };
    assert_eq!(manifest["metresPerSourceUnit"], ratio);
    assert_eq!(manifest["native"]["faces"], faces);
    assert_eq!(manifest["native"]["faceLimit"], 512);
    Ok(())
}
fn visuals(id: &str) -> Result<()> {
    let p = spec(id)?;
    let r = model(&fs::read(base(id).join("resource.toml"))?)?;
    let c = read(&dir(id).join("CRITERIA.json"))?;
    let mut names = BTreeSet::new();
    for (name, h) in c["originalTextures"].as_object().ok_or("no textures")? {
        names.insert(
            Path::new(name)
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("no name")?,
        );
        assert_eq!(
            stream::pin(&root().join(name), string(&h["sha256"])?)?.len(),
            index(&h["bytes"])?
        );
    }
    assert_eq!(names, BTreeSet::from(MAPS));
    let counts = if id == "sh018" {
        [[316, 1472, 860, 1216], [44, 152, 24, 16]]
    } else if id == "sh023" {
        [[1356, 0, 2128, 0], [322, 0, 190, 0]]
    } else if id == "sh016" {
        [[476, 0, 12360, 0], [212, 0, 888, 0]]
    } else {
        [[1356, 0, 2116, 0], [564, 0, 388, 0]]
    };
    for ((lod, file), expected) in [
        ("design", "visual.bin"),
        ("nativeDesign", "native-visual.bin"),
    ]
    .into_iter()
    .zip(counts)
    {
        let raw = fs::read(base(id).join(file))?;
        stream::header(
            &raw,
            string(&p["visual"])?,
            [expected.iter().sum::<usize>() * 3, 56],
        )?;
        let mut source = r[lod].clone();
        source["vertices"] = json!(Mesh::new(&source, num(&p["ratio"])?)?.points);
        assert_eq!(visuals::verify(&raw, &source)?, expected);
    }
    Ok(())
}
fn change(id: &str) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().canonicalize()?;
    for key in spec(id)?["pins"].as_object().ok_or("pins")?.keys() {
        fs::copy(base(id).join(key), path.join(key))?;
    }
    let mut args = vec!["--assets".to_owned(), path.display().to_string()];
    run(id, &args)?;
    args.push("--check".into());
    run(id, &args)?;
    if id == "sh018" {
        let studio = path.join("ONAGER-STUDIO.json");
        let original = fs::read(&studio)?;
        fs::write(&studio, b"stale")?;
        assert!(run(id, &args).is_err());
        assert_eq!(fs::read(&studio)?, b"stale");
        fs::write(studio, original)?;
    }
    fs::write(path.join("native-visual.bin"), b"changed")?;
    assert!(run(id, &args).is_err());
    fs::write(path.join("resource.toml"), b"changed")?;
    assert!(rebuild(id, &path).is_err());
    Ok(())
}
fn contacts(id: &str) -> Result<()> {
    let v = compute(id)?;
    assert_eq!(
        document(&v)?,
        fs::read(dir(id).join("CONTACT-RESULT.json"))?
    );
    let (gaps, mm, start, key) = if id == "sh023" {
        (
            vec![1961, 2746, 2090, 2090],
            41904,
            978,
            "cockpitCrossmemberJoint",
        )
    } else if id == "sh016" {
        (vec![1909, 2, 2, 173, 173], 39731, 979, "glazingJoints")
    } else {
        (vec![1793, 1206, 1018, 1018], 45437, 978, "cockpitJoints")
    };
    assert_eq!(
        v["clearanceMillimetres"]
            .as_object()
            .ok_or("no gaps")?
            .values()
            .map(index)
            .collect::<Result<Vec<_>>>()?,
        gaps
    );
    assert_eq!(v["alignedMillimetres"], mm);
    assert_eq!(v["offsetStartMillimetres"], start);
    assert!(
        (num(&v["sourceLipWitness"]["fraction"])? - 0.5).abs()
            < if id == "sh016" { 5e-14 } else { 5e-15 }
    );
    if id == "sh023" {
        assert_eq!(
            v[key]["sourceFaceHitCountsAboveBelow"],
            json!(([[1, 1]; 4]))
        );
        assert_eq!(
            v[key]["primaryBodyToCrossmemberVerticalGapMillimetres"],
            json!([360, 360])
        );
        return Ok(());
    }
    let joints = array(&v[key])?;
    assert_eq!(joints.len(), 2);
    for j in joints {
        assert_eq!(j["sourceFaceHitCountsAboveBelow"], json!(([[1, 1]; 4])));
    }
    Ok(())
}
fn provenance(id: &str) -> Result<()> {
    let c = read(&dir(id).join("CRITERIA.json"))?;
    let replay = &c["independentReplay"];
    for (folder, items) in [
        (root(), &replay["tools"]),
        (root(), &replay["fixtures"]),
        (dir(id), &c["air"]["reports"]),
    ] {
        for (name, h) in items.as_object().ok_or("no pins")? {
            stream::pin(&folder.join(name), string(h)?)?;
        }
    }
    let data = read(&dir(id).join("SURFACE-FIT.json"))?;
    let expected = if id == "sh018" {
        [(268, 276), (1178, 1184)]
    } else if id == "sh023" {
        [(1129, 1133), (2405, 2407)]
    } else if id == "sh016" {
        [(1102, 1460), (2102, 2175)]
    } else {
        [(626, 645), (914, 920)]
    };
    for (kind, (lower, upper)) in ["detailed", "native"].into_iter().zip(expected) {
        let summary = &data["summary"][kind];
        assert_eq!(summary["largestSample"]["certifiedLowerMillimetres"], lower);
        assert_eq!(summary["fullUpperMillimetres"], upper);
    }
    Ok(())
}
#[test]
fn crossed_or_incomplete_membership() {
    for overlap in [false, true] {
        let mut groups = vec![
            (String::new(), vec![0, 1, 2, 3]),
            (String::new(), vec![4, 5, 6, 7]),
        ];
        let f = || [[0, 1, 2]].into_iter();
        assert!(membership(&groups, f(), 8, overlap).is_ok());
        assert!(membership(&groups, [[0, 1, 4]].into_iter(), 8, overlap).is_err());
        assert!(membership(&groups, f(), 9, overlap).is_err());
        groups[0].1.push(0);
        assert!(membership(&groups, f(), 8, overlap).is_err());
    }
}
#[test]
fn near_misses() -> Result<()> {
    let t = [[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]].map(exact);
    assert!(contact::lip(&t, &exact([0., 1., 0.]), q(3.)?, [q(1.)?, q(-1.)?]).is_err());
    let pts = [[0, 1, 0], [4, 1, 0], [0, 1, 4]].map(|v| v.map(Z::from));
    for pos in [[0, 0, 0], [1, 0, 1]] {
        assert!(contact::inside(&pos.map(Z::from), std::slice::from_ref(&pts)).is_err());
    }
    let axis = [1, 0, 0].map(Z::from);
    assert!(
        contact::clearance(
            &[[0, 0, 0], [2, 0, 0]].map(|v| v.map(Z::from)),
            std::slice::from_ref(&axis),
            &axis,
            &Z::from(1)
        )
        .is_err()
    );
    Ok(())
}
macro_rules! cases {
    ($id:ident) => {
        mod $id {
            use super::*;
            const ID: &str = stringify!($id);
            #[test]
            fn original_packages() -> Result<()> {
                products(ID)
            }
            #[test]
            fn all_corners() -> Result<()> {
                visuals(ID)
            }
            #[test]
            fn refuse_changes() -> Result<()> {
                change(ID)
            }
            #[test]
            fn original_controls() -> Result<()> {
                contacts(ID)
            }
            #[test]
            fn pins_and_bounds() -> Result<()> {
                provenance(ID)
            }
        }
    };
}
cases!(sh016);
cases!(sh020);
cases!(sh023);
#[test]
fn original_activation() -> Result<()> {
    let c = read(&dir("sh023").join("CRITERIA.json"))?;
    let a = &c["legacyActiveNativeSuccessor"];
    let raw = stream::pin(
        &root().join(string(&a["activationArtifact"])?),
        string(&a["activationSha256"])?,
    )?;
    let text = std::str::from_utf8(&raw)?;
    let p = spec("sh023")?;
    for needle in [
        r#"static let id = "SH023""#,
        string(&a["sha256"])?,
        string(&p["pins"]["contract.toml"])?,
        "physical.nativeTriangles == 512",
        "physical.metresPerSourceUnit == 250_000.0 / 19_057.0",
    ] {
        assert!(text.contains(needle))
    }
    Ok(())
}
#[test]
fn calibration_accepts_only_exact_numeric_length() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut p = spec("sh023")?;
    for name in p["pins"].as_object().ok_or("pins")?.keys() {
        fs::copy(base("sh023").join(name), tmp.path().join(name))?;
    }
    let file = tmp.path().join("engineering.json");
    let mut data = read(&file)?;
    for (length, ok) in [
        (json!(40), true),
        (json!(40.0), true),
        (json!(40.00000000000001), false),
        (json!("40.0"), false),
    ] {
        data["targetDetailedLengthMetres"] = length;
        let raw = serde_json::to_vec(&data)?;
        p["pins"]["engineering.json"] = json!(sha(&raw));
        fs::write(&file, raw)?;
        assert_eq!(original("sh023", tmp.path(), &p).is_ok(), ok);
    }
    Ok(())
}
#[test]
fn onager_source_meshes() -> Result<()> {
    run("sh018", &["--check".into()])?;
    let m = read(&base("sh018").join("SOURCE-GEOMETRY.json"))?;
    assert_eq!(m["metresPerSourceUnit"], 1);
    assert_eq!(m["native"]["faces"], 236);
    assert_eq!(m["native"]["faceLimit"], 512);
    Ok(())
}
#[test]
fn onager_pins() -> Result<()> {
    provenance("sh018")
}
#[test]
fn onager_visuals() -> Result<()> {
    visuals("sh018")
}
#[test]
fn onager_changed_streams() -> Result<()> {
    change("sh018")
}
#[test]
fn onager_studio() -> Result<()> {
    let p = read(&dir("sh018").join("ONAGER-STUDIO.json"))?;
    let folder = base("sh018");
    let m = model(&fs::read(folder.join("resource.toml"))?)?;
    let groups = array(&p["detail"]["groups"])?
        .iter()
        .chain(array(&p["native"]["groups"])?)
        .map(|v| Ok(u8::try_from(index(v)?)?))
        .collect::<Result<Vec<_>>>()?;
    assert_eq!(
        groups,
        fs::read(folder.join("source-piece-membership.bin"))?
    );
    assert_eq!(p["nativeFaceMaterials"], m["nativeDesign"]["faceMaterials"]);
    assert!(p["engineering"].is_null());
    assert_eq!(
        array(&p["clearances"])?
            .iter()
            .map(|v| string(&v["name"]))
            .collect::<Result<BTreeSet<_>>>()?,
        BTreeSet::from([
            "left-pod-gap",
            "right-pod-gap",
            "underframe",
            "left-pipe-gap",
            "right-pipe-gap",
            "hatch-outer-strip"
        ])
    );
    Ok(())
}
#[test]
fn onager_contacts() -> Result<()> {
    let v = compute("sh018")?;
    assert_eq!(
        document(&v)?,
        fs::read(dir("sh018").join("CONTACT-RESULT.json"))?
    );
    assert_eq!(
        v["clearanceMillimetres"]
            .as_object()
            .ok_or("no gaps")?
            .values()
            .map(index)
            .collect::<Result<Vec<_>>>()?,
        [628, 628, 209, 138, 138, 4]
    );
    assert_eq!(v["alignedMillimetres"], 42618);
    assert_eq!(v["offsetStartMillimetres"], 979);
    assert_eq!(v["sourceLipWitness"]["fraction"], 0.5);
    assert_eq!(
        v["cockpitJoint"]["sourceFaceHitCountsAboveBelow"],
        json!(([[1, 1]; 4]))
    );
    assert!((num(&v["hatch"]["innerControlGapMillimetres"])? - 19.).abs() < 1e-8);
    let mut f = read(&dir("sh018").join("FIXTURES.json"))?;
    f["hatch"]["faceIndices"] = json!([7, 6]);
    let plans: Value = serde_json::from_str(include_str!(
        "../../../../../../crates/meridian-geometry/src/bin/hull-measure/onager/air/profiles.json"
    ))?;
    assert!(fixed("sh018", &plans["sh018"], &f).is_err());
    Ok(())
}
#[test]
fn onager_refuses_grazing_edges_open_volume_and_overlap() {
    let lip = [[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]].map(exact);
    let [x, a, b] = exact([3., 1., -1.]);
    assert!(contact::lip(&lip, &exact([0., 1., 0.]), x, [a, b]).is_err());
    let v = |p: [i32; 3]| p.map(Z::from);
    let top = [[[0, 1, 0], [4, 1, 0], [0, 1, 4]].map(v)];
    assert!(contact::inside(&v([0, 0, 0]), &top).is_err());
    assert!(contact::inside(&v([1, 0, 1]), &top).is_err());
    assert!(
        contact::clearance(
            &[v([0, 0, 0]), v([2, 0, 0])],
            &[v([1, 0, 0])],
            &v([1, 0, 0]),
            &Z::from(1)
        )
        .is_err()
    );
}
