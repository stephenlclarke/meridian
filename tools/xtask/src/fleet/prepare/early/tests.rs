use super::*;
use crate::{contact, fleet_tests::presentation::verify_visuals};
use sha1::Sha1;
use std::collections::BTreeSet;

fn check(id: &str, magic: &str, uses: [[usize; 4]; 2]) -> Result<()> {
    let profiles = parse(include_bytes!("../early.json"))?;
    let p = &profiles[id];
    let base = root().join("assets/fleet").join(id);
    let dir = root().join("integration").join(string(&p["folder"])?);
    let read = |f: &str| read_json(&dir.join(f));
    let criteria = read("CRITERIA.json")?;
    let files = source_files(id, &dir, &base, p)?;
    let frozen = read("FROZEN-SOURCES.json")?;
    assert_eq!(frozen["tree"], "68fec574df12ddf74acb14747e0dd6839f478642");
    for (path, pin) in frozen["paths"].as_object().ok_or("paths")? {
        let bytes = &files[path.rsplit('/').next().ok_or("missing name")?];
        let hash = Sha1::new()
            .chain_update(format!("blob {}\0", bytes.len()))
            .chain_update(bytes)
            .finalize();
        assert_eq!(
            pin["blob"],
            hash.iter().map(|v| format!("{v:02x}")).collect::<String>()
        );
    }
    let (products, report) = generate(id, p, &base, &dir)?;
    assert_eq!(
        document(&report)?,
        fs::read(dir.join("CONTACT-RESULT.json"))?
    );
    run(&[id.into(), "--check".into()])?;
    let studio = parse(&products.last().ok_or("no definition")?.1)?;
    let resource = model(&files["resource.toml"])?;
    verify_visuals(&base, &resource, magic, 1.)?;
    check_mesh(&studio, &resource, &base, p, uses)?;
    let dry = &parse(&files["finite-dry-source.json"])?["emptyDryReference"];
    let eng = &studio["engineering"];
    assert_eq!(eng["massKg"], p["mass"]);
    assert_eq!(eng["centerOfMass"], dry["centreMetres"]);
    for i in 0..3 {
        for j in 0..3 {
            assert_eq!(
                eng["inertia"][i][j],
                dry["inertiaAboutCentreOfMassKgM2"][i * 3 + j]
            );
            assert_eq!(eng["inertia"][i][j], eng["inertia"][j][i]);
        }
    }
    let fixture = read(if id == "sh042" {
        "FIXTURES.json"
    } else {
        "CONTACT-CANDIDATE.json"
    })?;
    assert_eq!(array(&studio["clearances"])?.len(), 7);
    for (probe, row) in array(&studio["clearances"])?
        .iter()
        .zip(array(&fixture["routes"])?)
    {
        assert_eq!(probe["name"], row["name"]);
        assert_eq!(probe["radiusMetres"], 0.1);
        for i in 0..3 {
            assert!(
                (num(&probe["start"][i])? - num(&probe["end"][i])? - num(&row["travel"][i])?).abs()
                    < 1e-10
            );
        }
    }
    let fit = read("SURFACE-FIT.json")?;
    let diff = read("ORIGINAL-DIFFERENCE.json")?;
    let delta = &diff["native"];
    let mut gaps = report["clearanceMillimetres"]
        .as_object()
        .ok_or("missing gaps")?
        .values()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    if id == "sh042" {
        assert_eq!(gaps, [813, 499, 499, 2248, 2725, 2725, 479]);
        assert_eq!(report["alignedMillimetres"], 41772);
        assert_eq!(report["offsetStartMillimetres"], 979);
        assert_eq!(report["sourceLipWitness"]["fraction"], 0.5);
        assert_eq!(studio["flight"]["maxSpeed"], 51.);
        assert_ne!(
            eng["centerOfMass"],
            parse(&files["engineering.json"])?["centreOfMassMetres"]
        );
        assert_eq!(
            criteria["hullStudio"]["sha256"],
            sha(&encode_line(&studio)?)
        );
        assert_eq!(
            fit["fullUpperMillimetres"],
            json!({"detailed":448,"native":2106})
        );
        assert_eq!(diff["detailed"]["strictLowerMillimetres"], 88);
        assert_eq!(delta["strictLowerMillimetres"], 2084);
        let groups = fs::read(base.join("source-piece-membership.bin"))?;
        let group = groups[index(&delta["mandatoryOppositeSourceVertex"])?];
        assert_eq!(
            read_json(&base.join("PIECES.json"))?["pieces"][usize::from(group)],
            "left-instrument-housing"
        );
        assert!(!groups[1996..].contains(&group));
        let housing = array(&fit["pieces"])?
            .iter()
            .find(|row| row["piece"] == "left-instrument-housing")
            .ok_or("missing housing")?;
        assert_eq!(
            housing["upperMillimetres"],
            json!({"detailed":344,"native":2106})
        );
        for (file, digest) in criteria["air"]["reports"].as_object().ok_or("air")? {
            assert_eq!(*digest, sha(&fs::read(dir.join(file))?));
        }
    } else {
        gaps.sort();
        assert_eq!(gaps, [984, 984, 1923, 1923, 3138, 3138, 3349]);
        assert_eq!(
            fit["fullUpperMillimetres"],
            json!({"detailed":1772,"native":5377})
        );
        let worst = array(&fit["pieces"])?
            .iter()
            .max_by_key(|v| v["upperMillimetres"]["native"].as_u64())
            .ok_or("piece")?;
        assert_eq!(worst["piece"], "left-louvre-4");
        assert_eq!(delta["mandatoryOppositeSourceVertex"], 1943);
        assert_eq!(delta["exactNearestFaces"], json!([109, 116]));
        assert_eq!(delta["strictLowerMillimetres"], 5088);
    }
    for section in [
        &criteria["independentReplay"]["tools"],
        &criteria["independentReplay"]["fixtures"],
        &criteria["replayPins"],
    ] {
        if let Some(pins) = section.as_object() {
            for (name, h) in pins {
                assert_eq!(*h, sha(&fs::read(root().join(name))?), "{name}");
            }
        }
    }
    Ok(())
}
#[test]
fn saker() -> Result<()> {
    check(
        "sh042",
        "SAKRVIZ1",
        [[304, 1296, 920, 1344], [32, 132, 36, 20]],
    )
}
#[test]
fn eagle() -> Result<()> {
    check(
        "sh043",
        "EAGLVIZ1",
        [[936, 864, 860, 1216], [120, 88, 24, 16]],
    )
}
#[test]
fn refuse_bad_contacts() {
    let z = |p: [i32; 3]| p.map(num_bigint::BigInt::from);
    let face = [[z([0, 1, 0]), z([4, 1, 0]), z([0, 1, 4])]];
    for (p, s) in [
        ([0, 0, 0], "parity ray hit a source edge"),
        ([1, 1, 1], "lies on a source face"),
        ([1, 0, 1], "left the source volume"),
    ] {
        assert_eq!(contact::inside(&z(p), &face), Err(s));
    }
    assert!(
        contact::clearance(
            &[z([0, 0, 0]), z([2, 0, 0])],
            &[z([1, 0, 0])],
            &z([1, 0, 0]),
            &1.into()
        )
        .is_err()
    );
    let q = |p: [i32; 3]| p.map(|i| Rational::from_integer(i.into()));
    assert!(
        contact::lip(
            &[q([0, 0, 0]), q([4, 0, 0]), q([0, 4, 0])],
            &q([0, 1, 0]),
            q([3, 0, 0])[0].clone(),
            [
                Rational::from_integer(1.into()),
                Rational::from_integer((-1).into())
            ]
        )
        .is_err()
    );
}

#[test]
fn scratch_assets_and_studio_are_validated_before_replacement() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dest = tmp.path().canonicalize()?;
    let assets = root().join("assets/fleet/sh042");
    let p = &parse(include_bytes!("../early.json"))?["sh042"];
    for f in p["hashes"].as_object().ok_or("hashes")?.keys() {
        fs::copy(assets.join(f), dest.join(f))?;
    }
    let args = |k: &str, f: &Path| vec!["sh042".into(), k.into(), f.to_string_lossy().into_owned()];
    let mut geometry = args("--assets", &dest);
    let visual = dest.join("native-visual.bin");
    let sentinel = dest.join("keep");
    fs::write(&sentinel, b"other")?;
    fs::hard_link(&sentinel, &visual)?;
    run(&geometry)?;
    assert_eq!(fs::read(&sentinel)?, b"other");
    geometry.push("--check".into());
    run(&geometry)?;
    fs::write(&visual, b"changed")?;
    assert!(run(&geometry).is_err());
    assert_eq!(fs::read(&visual)?, b"changed");
    fs::write(dest.join("resource.toml"), b"wrong")?;
    assert!(run(&geometry[..3]).is_err());
    fs::copy(assets.join("resource.toml"), dest.join("resource.toml"))?;
    let out = dest.join("studio.json");
    fs::hard_link(&sentinel, &out)?;
    let mut studio = args("--output", &out);
    run(&studio)?;
    studio.push("--check".into());
    run(&studio)?;
    assert_eq!(fs::read(&sentinel)?, b"other");
    for name in ["bad.txt", "../file.json", "absent/file.json"] {
        assert!(run(&args("--output", &dest.join(name))).is_err());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let link = dest.join("link.json");
        symlink(&sentinel, &link)?;
        assert!(run(&args("--output", &link)).is_err());
        symlink(&dest, dest.join("alias"))?;
        assert!(run(&args("--output", &dest.join("alias/studio.json"))).is_err());
        fs::write(dest.join("source.vertices"), b"keep first")?;
        fs::remove_file(&visual)?;
        symlink(&sentinel, &visual)?;
        assert!(run(&geometry[..3]).is_err());
        assert_eq!(fs::read(dest.join("source.vertices"))?, b"keep first");
        assert_eq!(fs::read(&sentinel)?, b"other");
    }
    Ok(())
}

fn check_mesh(
    studio: &Value,
    resource: &Value,
    base: &Path,
    p: &Value,
    uses: [[usize; 4]; 2],
) -> Result<()> {
    let mut slots = BTreeSet::new();
    for ((name, lod, bin), expected) in [
        ("design", "detail", "visual.bin"),
        ("nativeDesign", "native", "native-visual.bin"),
    ]
    .into_iter()
    .zip(uses)
    {
        let mesh = Mesh::new(&resource[name], 1.)?;
        let shipped = &studio[lod];
        let points = array(&shipped["vertices"])?;
        assert_eq!(
            &points[..mesh.points.len()],
            array(&mesh.source["vertices"])?
        );
        assert_eq!(points.len(), array(&shipped["groups"])?.len());
        for (original, face) in mesh.triangles.iter().zip(array(&shipped["triangles"])?) {
            for (i, k) in original.iter().zip(array(face)?) {
                assert_eq!(points[*i], points[index(k)?]);
            }
        }
        let raw = fs::read(base.join(bin))?;
        let mut counts = [0; 4];
        let mut touched = BTreeSet::new();
        for (i, tri) in mesh.triangles.iter().enumerate() {
            touched.extend(*tri);
            let [a, b, c] = tri.map(|v| mesh.points[v]);
            let [x, y, z] = cross(sub(b, a), sub(c, a));
            let norm = x.hypot(y).hypot(z);
            for v in 0..3 {
                let offset = 16 + 56 * (3 * i + v) + 12;
                for (k, f) in [x, y, z].iter().enumerate() {
                    assert_eq!(
                        raw[offset + 4 * k..offset + 4 * k + 4],
                        ((f / norm) as f32).to_le_bytes()
                    );
                }
            }
            let slot = mesh.source["faceTextures"][i]["texture"]
                .as_i64()
                .ok_or("texture")?;
            counts[if slot < 0 { 3 } else { slot as usize }] += 1;
        }
        assert_eq!(counts, expected);
        assert_eq!(touched.len(), mesh.points.len());
        for g in array(&studio[lod]["groups"])? {
            slots.insert(index(g)?);
        }
    }
    assert_eq!(slots, (0..index(&p["groups"])?).collect());
    Ok(())
}
mod classic;
