use super::*;
#[test]
fn harrier() -> Result<()> {
    check_original(
        "sh026",
        [[1828, 404, 6452, 200], [168, 144, 112, 88]],
        [154, 195, 1168, 1170],
        &[1036, 99, 851, 99],
        46493,
    )
}
#[test]
fn ibex() -> Result<()> {
    check_original(
        "sh027",
        [[912, 280, 700, 1216], [96, 48, 24, 16]],
        [287, 300, 3201, 3206],
        &[1997, 1010, 225, 225],
        42658,
    )
}
#[test]
fn okapi() -> Result<()> {
    check_original(
        "sh029",
        [[340, 268, 552, 1216], [68, 36, 0, 16]],
        [373, 386, 1600, 1611],
        &[628, 208, 628, 208, 29, 29, 29],
        45018,
    )
}
#[test]
fn sparrowhawk() -> Result<()> {
    check_original(
        "sh030",
        [[912, 280, 700, 1216], [128, 48, 24, 16]],
        [274, 295, 1325, 1328],
        &[1706, 528, 599, 1706, 528, 599],
        45278,
    )
}
#[test]
fn kite_interceptor() -> Result<()> {
    check_original(
        "sh031",
        [[912, 280, 700, 1216], [96, 48, 0, 16]],
        [210, 321, 1229, 1438],
        &[979, 448, 548, 979, 448, 548],
        44278,
    )
}
#[test]
fn panther_explorer() -> Result<()> {
    check_original(
        "sh032",
        [[1520, 1896, 940, 1240], [160, 128, 24, 40]],
        [437, 1001, 2127, 2170],
        &[328, 448, 558, 930, 304, 252, 213].repeat(2),
        43218,
    )
}
#[test]
fn stag_liner() -> Result<()> {
    check_original(
        "sh035",
        [[1216, 256, 780, 1240], [128, 24, 24, 40]],
        [685, 705, 3035, 3038],
        &[1440, 834, 748, 1440, 834, 748, 918],
        33278,
    )
}
fn check_original(
    id: &str,
    uses: [[usize; 4]; 2],
    fit: [usize; 4],
    gaps: &[usize],
    aligned: usize,
) -> Result<()> {
    let profiles = parse(include_bytes!("../classic.json"))?;
    let p = &profiles[id];
    let base = root().join("assets/fleet").join(id);
    let dir = root().join("integration").join(string(&p["folder"])?);
    let criteria = read_json(&dir.join("CRITERIA.json"))?;
    let resource = model(&fs::read(base.join("resource.toml"))?)?;
    let (products, report) = generate(id, p, &base, &dir)?;
    for (name, bytes) in &products {
        let file = if name == &p["studio"] {
            dir.join(name)
        } else {
            base.join(name)
        };
        assert_eq!(sha(bytes), sha(&fs::read(&file)?), "{name}");
        assert!(*bytes == fs::read(file)?);
    }
    let studio = parse(&products.last().ok_or("definition")?.1)?;
    assert!(studio["engineering"].is_null());
    if matches!(id, "sh026" | "sh027" | "sh029") {
        assert_eq!(
            studio["nativeFaceMaterials"],
            resource["nativeDesign"]["faceMaterials"]
        );
    } else {
        assert!(studio.get("nativeFaceMaterials").is_none());
    }
    verify_visuals(&base, &resource, string(&p["visual"])?, 1.)?;
    check_mesh(&studio, &resource, &base, p, uses)?;
    let authority = &criteria[if id == "sh026" {
        "legacyRuntimeAuthority"
    } else {
        "legacyMetreAuthority"
    }];
    let mut sources = vec![];
    for entry in array(&authority["files"])? {
        let raw = fs::read(root().join(string(&entry["artifact"])?))?;
        assert_eq!(entry["sha256"], sha(&raw));
        sources.push(String::from_utf8(raw)?);
    }
    let (a, b) = (&sources[0], &sources[1]);
    if id == "sh026" {
        assert!(
            a.contains("ship.id == \"SH026\"") && a.contains("return (ship.id, native.rawMesh)")
        );
        assert!(
            b.contains("ShipCatalogue.ship(\"SH026\")")
                && b.contains("let collision = native.rawMesh")
        );
    } else {
        assert!(a.contains(string(&p["hashes"]["contract.toml"])?));
        assert!(b.contains("metresPerSourceUnit = 1"));
        if id == "sh032" {
            assert!(a.contains("Panther Explorer") && a.contains(string(&p["digest"])?));
            assert!(
                b.contains("OriginalPantherFamilyActivation.registration(for: definition.id)")
                    && b.contains("model.sourcePath == approved.modelPath")
                    && b.contains("model.sourceSHA256 == approved.modelSHA256")
            );
        } else {
            assert!(
                a.contains(&format!("static let id = \"{}\"", id.to_uppercase()))
                    && a.contains("physical.metresPerSourceUnit == 1")
            );
            assert!(b.contains(string(&p["archive"])?) && b.contains(string(&p["digest"])?));
        }
    }
    for (name, entry) in criteria["originalTextures"].as_object().ok_or("textures")? {
        let bytes = fs::read(root().join(name))?;
        assert_eq!(entry["sha256"], sha(&bytes));
        assert_eq!(entry["bytes"], bytes.len());
    }
    for pins in [
        &criteria["independentReplay"]["tools"],
        &criteria["independentReplay"]["fixtures"],
        &criteria["replayPins"],
    ] {
        if let Some(pins) = pins.as_object() {
            for (f, h) in pins {
                assert_eq!(*h, sha(&fs::read(root().join(f))?), "{f}");
            }
        }
    }
    for (name, h) in criteria["air"]["reports"].as_object().ok_or("reports")? {
        assert_eq!(*h, sha(&fs::read(dir.join(name))?), "{name}")
    }
    let bounds = read_json(&dir.join("SURFACE-FIT.json"))?;
    for (i, k) in ["detailed", "native"].into_iter().enumerate() {
        let row = &bounds["summary"][k];
        assert_eq!(
            row["largestSample"]["certifiedLowerMillimetres"],
            fit[i * 2]
        );
        assert_eq!(row["fullUpperMillimetres"], fit[i * 2 + 1]);
    }
    assert!(document(&report)? == fs::read(dir.join("CONTACT-RESULT.json"))?);
    assert_eq!(report["alignedMillimetres"], aligned);
    assert_eq!(report["offsetStartMillimetres"], 979);
    assert!((num(&report["sourceLipWitness"]["fraction"])? - 0.5).abs() < 1e-14);
    assert_eq!(
        report["clearanceMillimetres"]
            .as_object()
            .ok_or("gaps")?
            .values()
            .map(index)
            .collect::<Result<Vec<_>>>()?,
        gaps
    );
    let routes = read_json(&dir.join("FIXTURES.json"))?;
    for (probe, route) in array(&studio["clearances"])?
        .iter()
        .zip(array(&routes["routes"])?)
    {
        assert_eq!(probe["name"], route["name"]);
        let delta = sub(point(&probe["start"])?, point(&probe["end"])?);
        assert!(
            sub(delta, point(&route["travel"])?)
                .iter()
                .all(|v| v.abs() < 1e-12)
        );
    }
    let tmp = tempfile::tempdir()?;
    let dest = tmp.path().canonicalize()?;
    for f in p["hashes"].as_object().ok_or("pins")?.keys() {
        fs::copy(base.join(f), dest.join(f))?;
    }
    let args = [
        id.into(),
        "--assets".into(),
        dest.to_string_lossy().into_owned(),
        "--check".into(),
    ];
    run(&args[..3])?;
    run(&args)?;
    fs::write(dest.join("native-visual.bin"), b"changed")?;
    assert!(run(&args).is_err());
    fs::write(dest.join("resource.toml"), b"wrong hull")?;
    assert!(run(&args[..3]).is_err());
    Ok(())
}

#[test]
fn failed_studio_writer_keeps_the_previous_definition_and_cleans_up() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().canonicalize()?;
    let original = dir.join("studio.json");
    fs::write(&original, b"original")?;
    assert_eq!(
        aperture::scout::cli::destination(&tmp.path().join("studio.json"), &original)?,
        original
    );
    let result = replace_with(&original, |file| {
        file.write_all(b"partial")?;
        Err(std::io::Error::other("interrupted"))
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&original)?, b"original");
    assert_eq!(fs::read_dir(dir)?.count(), 1);
    Ok(())
}
