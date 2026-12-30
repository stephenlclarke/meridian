use super::*;
use regex::Regex;
#[test]
fn original_sources_and_support_replay() -> Result<()> {
    run(&["--check".into()])?;
    let p = spec()?;
    let files = inputs(&p, |key, _| Ok(fs::read(base().join(key))?))?.0;
    for key in files.keys() {
        assert!(
            inputs(&p, |k, path| {
                assert!(
                    path == "LICENSE"
                        || path.starts_with("Tests/")
                        || path.starts_with("docs/")
                        || path.starts_with("Sources/")
                );
                let mut b = files[k].clone();
                if k == key {
                    b.push(0)
                }
                Ok(b)
            })
            .is_err()
        );
    }
    let tmp = tempfile::Builder::new()
        .prefix("legacy with spaces ")
        .tempdir()?;
    let dir = tmp.path().canonicalize()?;
    assert!(run(&["--legacy-repo".into(), dir.to_string_lossy().into_owned()]).is_err());
    let file = dir.join("support-source-indices.bin");
    let raw = fs::read(base().join("support-source-indices.bin"))?;
    let mut bad = raw.clone();
    bad[0] ^= 1;
    fs::write(&file, &bad)?;
    assert!(prepare::early::publish(&[(file.clone(), raw)], true).is_err());
    assert_eq!(fs::read(file)?, bad);
    Ok(())
}
#[test]
fn original_canonical_seams_and_membership() -> Result<()> {
    let p = spec()?;
    let r = model(&fs::read(base().join("resource.toml"))?)?;
    let mut d = Mesh::new(&r["design"], 1.)?;
    let (_, owners, ids) = support::partition(&d, &p, false)?;
    let n = Mesh::new(&r["nativeDesign"], 1.)?;
    let (_, native, other) = support::partition(&n, &p, true)?;
    let mut count = vec![0; 3180];
    for k in 0..37 {
        for &i in &ids[k] {
            count[i] += 1
        }
        for &i in &other[k] {
            count[3008 + i] += 1
        }
        if (2..10).contains(&k) {
            assert_eq!(ids[k].len() + other[k].len(), 116);
            assert_eq!(
                owners
                    .iter()
                    .chain(&native)
                    .filter(|&&piece| piece as usize == k)
                    .count(),
                200
            );
        }
    }
    for (i, n) in count.iter().enumerate() {
        let on_seam = (676..1444).contains(&i) && (i - 676) % 96 < 12 || (3052..3084).contains(&i);
        assert_eq!(*n, if on_seam { 2 } else { 1 });
    }
    let seam = owners.iter().position(|&p| p == 2).ok_or("no loop")?;
    d.triangles[seam].swap(1, 2);
    assert!(support::partition(&d, &p, false).is_err());
    Ok(())
}
#[test]
fn visual_records_and_legacy_pins() -> Result<()> {
    for (file, hash) in [
        (
            "encode_goshawk_visual.py",
            "9e524e9a32a237d71d212c8b5c34ecf12cde5a8e08885b1d03991b95c278f61c",
        ),
        (
            "encode_goshawk_visual_untextured.py",
            "a70de68ab1e3cb76e13b4aa832e67c18101c8102dce6e21beb623f862878c9fa",
        ),
    ] {
        assert_eq!(
            sha(&crate::geometry_history::historical_asset(&format!(
                "tools/{file}"
            ))?),
            hash
        );
    }
    let folder = root().join("assets/fleet/sh008");
    let source = read(
        &folder.join("resource.toml"),
        "aafcb5dfec2cb5d141316756daae267888bf3541383f4f155c2561a4d7dd0bb7",
    )?;
    let mesh = Mesh::new(&source["design"], 1.)?;
    for allow in [true, false] {
        assert_eq!(
            mesh.visual("GOSHVIZ1", false, allow)?,
            fs::read(folder.join("visual.bin"))?
        )
    }
    let mut r = model(&fs::read(base().join("resource.toml"))?)?;
    let raw = fs::read(base().join("visual.bin"))?;
    assert_eq!(&raw[..8], b"SH019VZ1");
    let mut copy = raw.clone();
    for row in copy[16..].as_chunks_mut::<56>().0 {
        if row[48..52] == 3u32.to_le_bytes() {
            row[48..52].copy_from_slice(&u32::MAX.to_le_bytes())
        }
    }
    assert_eq!(visuals::verify(&copy, &r["design"])?[3], 1216);
    let hash = raw.iter().fold(0xcbf29ce484222325u64, |a, b| {
        (a ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    let render = fs::read_to_string(
        root().join("crates/meridian-desktop/src/mule_render/showroom/visual_assets.rs"),
    )?
    .replace('_', "");
    assert!(render.contains(&format!("GAZELLEVISUALFNV: u64 = {hash:#x}")));
    r["design"]["faceTextures"][0]["texture"] = json!(3);
    assert!(
        Mesh::new(&r["design"], 1.)?
            .visual("SH019VZ1", false, true)
            .is_err()
    );
    Ok(())
}
#[test]
fn runtime_constraints() -> Result<()> {
    let runtime = fs::read_to_string(root().join("crates/meridian-core/src/gazelle.rs"))?;
    let code = runtime.split_whitespace().collect::<String>();
    for (k, file) in [
        ("RESOURCE", "resource.toml"),
        ("CONTRACT", "contract.toml"),
        ("NATIVE_SOURCE", "native-source.json"),
    ] {
        assert!(code.contains(&format!(
            "GAZELLE_{k}_SHA256:&str=\"{}\"",
            sha(&fs::read(base().join(file))?)
        )));
    }
    for term in [
        "MAX_SPEED_UNITS:f32=43.0",
        "NATIVE_EXACT_FACE_LIMIT:usize=512",
        "NATIVE_FACES:usize=304",
        "METRES_PER_SOURCE_UNIT:f64=1.0",
    ] {
        assert!(code.contains(&format!("GAZELLE_{term};")))
    }
    assert!(!runtime.contains("dry_mass_kilograms"));
    let flight = fs::read_to_string(
        root().join("crates/meridian-core/src/flight/goshawk_validation/tests.rs"),
    )?;
    for pattern in [
        r"inbound\(0.0,\s*220.0,\s*43.0\)",
        r"speed in \[0.0,\s*43.0_f32.next_up\(\)\]",
    ] {
        assert!(Regex::new(pattern)?.is_match(&flight))
    }
    Ok(())
}
