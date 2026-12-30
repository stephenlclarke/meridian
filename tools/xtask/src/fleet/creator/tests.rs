use super::*;

fn words(code: &str, name: &str) -> Result<Vec<u64>> {
    let (_, decl) = code
        .split_once(&format!("const ORIGINAL_{name}:"))
        .ok_or("missing original constant")?;
    let value = decl
        .split_once('=')
        .and_then(|(_, s)| s.split_once(';'))
        .ok_or("missing value")?
        .0;
    value
        .trim()
        .trim_matches(['[', ']'])
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|v| {
            let v = v.replace('_', "");
            Ok(if let Some(hex) = v.strip_prefix("0x") {
                u64::from_str_radix(hex, 16)?
            } else {
                v.parse()?
            })
        })
        .collect()
}

fn runtime(p: &Value, files: &Outputs) -> Result<()> {
    let dir = root().join("crates/meridian-core/src");
    let slug = string(&p["slug"])?;
    let code = fs::read_to_string(dir.join(format!("{slug}.rs")))?;
    let tests = fs::read_to_string(dir.join(slug).join("tests.rs"))?;
    let physical = parse(&files["physical.json"])?;
    for (field, key, name) in [
        ("center_of_mass_metres", "centreOfMassMetres", "COM"),
        (
            "inertia_about_center_kg_m2",
            "inertiaAboutCentreOfMassKgM2",
            "INERTIA",
        ),
    ] {
        let values = code
            .split_once(&format!("{field}:"))
            .and_then(|(_, s)| s.split_once('['))
            .and_then(|(_, s)| s.split_once(']'))
            .ok_or("missing physical field")?
            .0;
        let expected = array(&physical[key])?
            .iter()
            .map(|x| Ok(num(x)?.to_bits()))
            .collect::<Result<Vec<u64>>>()?;
        assert_eq!(
            values
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<f64>().map(f64::to_bits))
                .collect::<std::result::Result<Vec<_>, _>>()?,
            expected
        );
        assert_eq!(words(&tests, &format!("{name}_BITS"))?, expected);
    }
    let compact = code.split_whitespace().collect::<String>();
    assert_eq!(
        words(&tests, "MASS_KG")?,
        [index(&physical["dryMassKilograms"])? as u64]
    );
    assert!(compact.contains(&format!("dry_mass_kilograms:{},", p["mass"])));
    let (prefix, vertex) = match slug {
        "goshawk_custom" => ("CUSTOM", 6),
        "mole_prospector" => ("PROSPECTOR", 1776),
        "peregrine_mk_i" => ("PEREGRINE_I", 96),
        "zebra" => ("ZEBRA", 96),
        _ => ("RAVEN", 96),
    };
    let ratio = string(&physical["metresPerSourceUnitExact"])?.parse::<Rational>()?;
    let a = ratio.numer().to_u64().ok_or("invalid numerator")?;
    let b = ratio.denom().to_u64().ok_or("invalid denominator")?;
    assert_eq!(words(&tests, "SCALE")?, [a, b]);
    assert_eq!(
        words(&tests, "SCALE_BITS")?,
        [ratio.to_f64().ok_or("invalid scale")?.to_bits()]
    );
    let data = model(&files["resource.toml"])?;
    let mut mesh = Mesh::new(&data["design"], 1.)?;
    exact(&mut mesh, i64::try_from(a)?, i64::try_from(b)?)?;
    assert_eq!(
        words(&tests, &format!("VERTEX{vertex}_BITS"))?,
        mesh.points[vertex].map(f64::to_bits)
    );
    for (field, name) in [("CONTRACT", "contract.toml"), ("PHYSICAL", "physical.json")] {
        assert!(compact.contains(&format!(
            "{prefix}_{field}_SHA256:&str=\"{}\";",
            sha(&files[name])
        )));
    }
    if matches!(prefix, "PEREGRINE_I" | "ZEBRA") {
        assert!(compact.contains(&format!("{prefix}_NATIVE_EXACT_FACE_LIMIT:usize=512;")))
    }
    let speed = format!(
        "{:.1}",
        num(&model(&files["contract.toml"])?["performance"]["maxSpeed"])?
    );
    assert!(compact.contains(&format!("{prefix}_MAX_SPEED_UNITS:f32={speed};")));
    let world = fs::read_to_string(dir.join("flight/goshawk_validation/tests.rs"))?;
    let name = slug.strip_prefix("goshawk_").unwrap_or(slug);
    let body = world
        .split_once(&format!(
            "fn {name}_world_enforces_own_r3_speed_and_snapshot_scope"
        ))
        .ok_or("missing speed test")?
        .1
        .split("\nfn ")
        .next()
        .ok_or("empty test")?
        .split_whitespace()
        .collect::<String>();
    assert!(body.contains(&format!("inbound(0.0,220.0,{speed})")));
    assert!(body.contains(&format!("speedin[0.0,{speed}_f32.next_up()]")));
    Ok(())
}

fn validate_pieces(key: &str, p: &Value, files: &Outputs, out: &Outputs) -> Result<()> {
    let map = parse(&out["COMPONENT-PIECES.json"])?;
    let names = array(&map["pieces"])?;
    let layers = [array(&map["detailed"])?, array(&map["nativeCandidate"])?];
    assert_eq!(names.len(), index(&p["pieces"])?);
    let slots = layers
        .iter()
        .flat_map(|level| level.iter())
        .map(|part| index(&part["piece"]))
        .collect::<Result<BTreeSet<_>>>()?;
    assert_eq!(slots, (0..names.len()).collect());
    let manifest = parse(&out["MANIFEST.json"])?;
    assert_eq!(manifest["id"], key.to_uppercase());
    assert_eq!(
        manifest["physicalAuthority"]["sha256"],
        sha(&files["physical.json"])
    );
    assert_eq!(manifest["nativeCandidate"]["exactFaceLimit"], 512);
    assert!(index(&manifest["nativeCandidate"]["faces"])? > 512);
    match key {
        "sh010" => {
            for level in layers {
                for (i, part) in level.iter().rev().take(4).enumerate() {
                    assert_eq!(part["piece"], 72 - i)
                }
            }
        }
        "sh015" => {
            assert_eq!(names[15..17], ["wing_pair member 0", "wing_pair member 1"]);
            assert_eq!(
                names[48..50],
                [
                    "broken spar raised shoulder (negative X)",
                    "broken spar raised shoulder (positive X)"
                ]
            )
        }
        "sh017" => {
            for (side, head) in [("negative X", 52), ("positive X", 58)] {
                assert_eq!(names[head], format!("boring head ({side})"));
                for i in 0..4 {
                    assert_eq!(
                        names[head + 1 + i],
                        format!("boring head collar ({side}) axial {i}")
                    );
                    assert!(layers[1].iter().all(|p| p["piece"] != head + 1 + i));
                }
            }
        }
        "sh021" => {
            assert_eq!(
                names[30..32],
                ["keel cross bridge (aft)", "keel cross bridge (forward)"]
            );
            assert_eq!(manifest["nativeCandidate"]["faces"], 744);
            assert_eq!(
                manifest["nativeAlternative"]["status"],
                parse(&files["native-candidate-blueprint.json"])?["status"]
            )
        }
        "sh022" => {
            assert_eq!(names[0], "pods explicit member 0");
            assert_eq!(names[15], "pods explicit member 1");
            assert_eq!(
                names[30..33],
                [
                    "fork longitudinal envelope (negative X)",
                    "fork longitudinal envelope (positive X)",
                    "fork aft cross bridge"
                ]
            );
            assert_eq!(manifest["nativeCandidate"]["faces"], 964);
            let receipt = parse(&files[candidate::FILE])?;
            assert_eq!(receipt["peerProposal"]["reportedOriginalNativeFaces"], 964);
            let actual = &receipt["laterQualificationInputs"];
            assert_eq!(
                actual["cache"],
                json!({"path":"actual-run/candidates/SH022.json","bytes":68833,"sha256":"bde6d62a7afe085e73027db3b57ea715615bff89e4de0b2fe82af9c07e52d70f"})
            );
            assert_eq!(actual.get("candidateFaceCount"), Some(&Value::Null));
            assert_eq!(
                manifest["separateNativeCandidate"]["status"],
                "CACHED_INPUT_UNQUALIFIED_NOT_SELECTED"
            );
            for name in object(&p["candidate"])?.keys() {
                let bad = object(&p["candidate"])?
                    .keys()
                    .map(|n| (n.clone(), n.as_bytes().to_vec()))
                    .collect();
                assert!(candidate::receipt(p, &bad).is_err(), "{name}")
            }
        }
        _ => return Err("unknown creator".into()),
    }
    Ok(())
}

fn check(key: &str) -> Result<()> {
    let p = &policies()?[key];
    let mut files = inputs(key, p, None)?;
    let out = build(key, p, &files)?;
    verify(&root().join("assets/fleet").join(key), p, &out)?;
    validate_pieces(key, p, &files, &out)?;
    runtime(p, &files)?;
    let temp = tempfile::tempdir()?;
    for (name, data) in &out {
        fs::write(temp.path().join(name), data)?;
    }
    if key != "sh010" {
        let mut wrong = files.clone();
        wrong.insert(
            "resource.toml".into(),
            fs::read(root().join("assets/fleet/sh010/resource.toml"))?,
        );
        assert!(build(key, p, &wrong).is_err());
    }
    let path = temp.path().join("source-triangles.bin");
    fs::write(&path, b"damaged")?;
    assert!(verify(temp.path(), p, &out).is_err());
    assert_eq!(fs::read(path)?, b"damaged");
    for name in files.keys().cloned().collect::<Vec<_>>() {
        let item = files.get_mut(&name).ok_or("missing input")?;
        item.push(32);
        assert!(build(key, p, &files).is_err(), "{name}");
        files.get_mut(&name).ok_or("missing input")?.pop();
    }
    let resource = model(&files["resource.toml"])?;
    let mesh = Mesh::new(&resource["design"], 1.)?;
    let mut owner = parse(&files["ownership.json"])?;
    let parts = owner["models"]["design"]["parts"]
        .as_array_mut()
        .ok_or("empty parts")?;
    parts[0]["exactMaterialRuns"][0]["material"] = json!("changed");
    assert!(partition::stage(&mesh, parts, p, 0, &mut vec![]).is_err());
    parts.remove(0);
    assert!(partition::stage(&mesh, parts, p, 0, &mut vec![]).is_err());
    files.insert(
        "resource.toml".into(),
        fs::read(root().join("assets/fleet/sh008/resource.toml"))?,
    );
    assert!(build(key, p, &files).is_err());
    Ok(())
}
#[test]
fn sh010() -> Result<()> {
    check("sh010")
}
#[test]
fn sh015() -> Result<()> {
    check("sh015")
}
#[test]
fn sh017() -> Result<()> {
    check("sh017")
}
#[test]
fn sh021() -> Result<()> {
    check("sh021")
}
#[test]
fn sh022() -> Result<()> {
    check("sh022")
}

#[test]
fn showroom_visual_fingerprints() -> Result<()> {
    let renderer =
        fs::read_to_string(root().join("crates/meridian-desktop/src/mule_render/showroom.rs"))?
            .replace('_', "");
    for (key, prefix, n) in [("sh021", "ZEBRA", 7584_u32), ("sh022", "PEREGRINEI", 10452)] {
        let pack = fs::read(root().join("assets/fleet").join(key).join("visual.bin"))?;
        assert_eq!(&pack[..8], format!("{}VZ1", key.to_uppercase()).as_bytes());
        assert_eq!(pack[8..12], n.to_le_bytes());
        assert_eq!(pack[12..16], 56_u32.to_le_bytes());
        let digest = pack.iter().fold(0xcbf29ce484222325u64, |a, &b| {
            (a ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        assert!(renderer.contains(&format!("{prefix}VISUALFNV: u64 = 0x{digest:016x};")));
    }
    Ok(())
}
#[test]
fn immutable_staging() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let repo = dir.path().join("-source with spaces");
    fs::create_dir_all(repo.join("nested"))?;
    let git = |args: &[&str]| -> Result<String> {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()?;
        if !out.status.success() {
            return Err(String::from_utf8(out.stderr)?.into());
        }
        Ok(String::from_utf8(out.stdout)?.trim().to_string())
    };
    git(&["init", "-q", "--object-format=sha1"])?;
    fs::write(repo.join(".gitattributes"), "* -text\n")?;
    let list = policies()?;
    for key in ["sh015", "sh021", "sh022"] {
        let pins = &list[key]["pins"];
        let files = inputs(key, &list[key], None)?;
        for (name, row) in object(pins)? {
            let file = repo.join(string(&row[0])?);
            fs::create_dir_all(file.parent().ok_or("bad path")?)?;
            fs::write(file, &files[name])?;
        }
        git(&["add", "--all"])?;
        git(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=no-hooks",
            "commit",
            "-qm",
            key,
        ])?;
        let rev = git(&["rev-parse", "HEAD"])?;
        fs::write(repo.join(string(&pins["resource.toml"][0])?), "modified")?;
        let blobs = pinned_blobs(&repo, &rev, pins)?;
        for name in object(pins)?.keys() {
            assert_eq!(blobs[name], files[name])
        }
        assert!(pinned_blobs(&repo.join("nested"), &rev, pins).is_err());
        assert!(pinned_blobs(&repo, "HEAD", pins).is_err());
        assert!(pinned_blobs(&repo, &rev, &json!({"missing":["absent",""]})).is_err());
        assert!(pinned_blobs(&repo.join("absent"), &rev, pins).is_err());
    }
    Ok(())
}
#[test]
fn mole_siblings() -> Result<()> {
    let dir = root().join("crates/meridian-desktop/src/docked_screens/data");
    let objects = fs::read_to_string(dir.join("objects.tsv"))?;
    let specs = fs::read_to_string(dir.join("specifications.tsv"))?;
    let criteria = parse(&fs::read(
        root().join("integration/sh017-mole-prospector/CRITERIA.json"),
    )?)?;
    let pair = &criteria["joinedRegression"]["siblingIdentity"];
    let selected = objects
        .lines()
        .filter(|s| s.starts_with("SH016\t") || s.starts_with("SH017\t"))
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 2);
    for (i, (id, name, speed)) in [
        ("SH016", "Mole Miner", 25),
        ("SH017", "Mole Prospector", 29),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            selected[i].split('\t').take(2).collect::<Vec<_>>(),
            [id, name]
        );
        assert_eq!(pair[id]["name"], name);
        assert_eq!(pair[id]["maxSpeedUnits"], speed);
        assert_eq!(pair[id]["nativeExactFaceLimit"], 512);
        for (field, value) in [
            ("performance\tmaxSpeed", format!("{speed}.0")),
            ("geometry\tnativeFaceLimit", "512".into()),
        ] {
            assert_eq!(
                specs
                    .lines()
                    .filter_map(|s| s
                        .strip_prefix(&format!("{id}\t{field}\t"))?
                        .split('\t')
                        .next())
                    .collect::<Vec<_>>(),
                [value]
            );
        }
    }
    let p = &policies()?["sh017"];
    let mut source = inputs("sh017", p, None)?;
    for (field, file) in [
        ("frozenResourceSha256", "resource.toml"),
        ("frozenContractSha256", "contract.toml"),
    ] {
        assert_eq!(pair["SH017"][field], sha(&source[file]));
        assert_ne!(pair["SH017"][field], pair["SH016"][field]);
    }
    let renamed = std::str::from_utf8(&source["resource.toml"])?.replacen(
        "id = \"SH017\"",
        "id = \"SH016\"",
        1,
    );
    assert_ne!(renamed.as_bytes(), source["resource.toml"]);
    source.insert("resource.toml".into(), renamed.into_bytes());
    assert!(build("sh017", p, &source).is_err());
    Ok(())
}
