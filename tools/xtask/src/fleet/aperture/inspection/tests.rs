use super::*;
fn work() -> Result<PathBuf> {
    Ok(root().canonicalize()?)
}
#[test]
fn author_every_package_and_retain_corner_order() -> Result<()> {
    let base = work()?;
    let table = registry()?;
    for (id, r) in table.as_object().ok_or("registry")? {
        let key = id.to_ascii_lowercase();
        let (path, bytes) = rebuild(&base, Path::new(&key))?;
        assert_eq!(sha(&bytes), sha(&fs::read(&path)?), "{id}");
        prepare::early::publish(&[(path, bytes.clone())], true)?;
        let doc: Value = serde_json::from_slice(&bytes)?;
        assert_eq!(doc["id"], *id);
        if r["faces"].is_array() {
            assert_eq!(doc["schema"], 2);
            assert!(doc["flight"]["maxSpeed"].is_null() && doc["engineering"].is_null());
        }
        if matches!(id.as_str(), "SH156" | "SH161") {
            let (scale, d, n) = if id == "SH156" {
                (90000. / 1699., 4072, 904)
            } else {
                (1000000. / 22443., 2052, 788)
            };
            assert_eq!(num(&doc["metresPerUnit"])?, scale);
            assert_eq!(array(&doc["detail"]["triangles"])?.len(), d);
            assert_eq!(array(&doc["native"]["triangles"])?.len(), n);
        }
        if id == "SH103" {
            assert_eq!(doc["metresPerUnit"], 1);
            let resource = model(&fs::read(base.join("assets/fleet/sh103/resource.toml"))?)?;
            let detail = &resource["design"];
            let rows = array(&doc["faceTextures"])?;
            assert_eq!(rows.len(), 2328);
            for (i, row) in rows.iter().enumerate() {
                let old = &detail["faceTextures"][i];
                assert_eq!(row["uv"], old["uv"]);
                let t = old["texture"].as_i64().ok_or("missing texture")?;
                assert_eq!(
                    row["texture"],
                    if t < 0 {
                        Value::Null
                    } else {
                        detail["textures"][t as usize]["asset"].clone()
                    }
                )
            }
        }
    }
    run(&[
        "integration/sh002-gyrfalcon-assault/SOURCE.json".into(),
        "--check".into(),
    ])?;
    run(&["sh141".into(), "--check".into()])
}
#[test]
fn port_and_native_revision() -> Result<()> {
    let base = work()?;
    let folder = base.join("assets/fleet/sh141");
    let mut source = model(&fs::read(folder.join("resource.toml"))?)?;
    let archive: Value = serde_json::from_slice(&fs::read(folder.join("native-export.json"))?)?;
    let mut doc: Value = serde_json::from_slice(&rebuild(&base, Path::new("sh141"))?.1)?;
    for (a, b) in [("design", "detail"), ("nativeDesign", "native")] {
        let old = Mesh::new(&source[a], 1.)?;
        let new = Mesh::new(&doc[b], 1.)?;
        assert_eq!(old.triangles.len(), new.triangles.len());
        for (x, y) in old.triangles.iter().zip(new.triangles) {
            assert_eq!(x.map(|i| old.points[i]), y.map(|i| new.points[i]));
            assert!(
                y.iter()
                    .all(|&i| doc[b]["groups"][i] == doc[b]["groups"][y[0]])
            );
        }
    }
    assert_eq!(rings::separation(&doc)?, 1.);
    doc["native"]["groups"] = json!(vec![0; array(&doc["native"]["vertices"])?.len()]);
    assert!(rings::separation(&doc)? < 0. && rings::clearance(&mut doc).is_err());
    assert!(
        rings::split(
            &json!({"vertices":[[32,0,0],[34,0,0],[34,1,0]],"faces":[[0,1,2]]}),
            0
        )
        .is_err()
    );
    source["nativeDocking"]["tunnelDepth"] = json!(118);
    assert!(rings::entrance(&source, &archive).is_err());
    source["nativeDocking"]["tunnelDepth"] = json!(119);
    source["nativeDesign"]["faces"]
        .as_array_mut()
        .ok_or("faces")?
        .pop();
    assert!(rings::entrance(&source, &archive).is_err());
    Ok(())
}
fn copy(base: &Path, path: &str) -> Result<PathBuf> {
    let out = base.join(path);
    fs::create_dir_all(out.parent().ok_or("directory")?)?;
    fs::copy(root().join(path), &out)?;
    Ok(out)
}
const RECEIPT: &str = "integration/sh002-gyrfalcon-assault/SOURCE.json";
const SOURCE: &str = "assets/fleet/sh002/resource.toml";
#[test]
fn strict_selection_and_atomic_rebuild() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?;
    for bad in [
        "../sh002",
        "integration/arbitrary/SOURCE.json",
        "integration/sh002-alternate-assault/SOURCE.json",
        "integration/sh002-gyrfalcon-assault/local.json",
        "integration/../integration/sh002-gyrfalcon-assault/SOURCE.json",
        RECEIPT,
    ] {
        assert!(rebuild(&base, Path::new(bad)).is_err())
    }
    let path = copy(&base, RECEIPT)?;
    let resource = copy(&base, SOURCE)?;
    let mut receipt: Value = serde_json::from_slice(&fs::read(&path)?)?;
    for id in ["SH003", "../sh002"] {
        receipt["id"] = json!(id);
        fs::write(&path, serde_json::to_vec(&receipt)?)?;
        assert!(rebuild(&base, &path).is_err());
    }
    receipt["id"] = json!("SH002");
    fs::write(&path, serde_json::to_vec(&receipt)?)?;
    let output = rebuild(&base, &path)?;
    fs::write(&output.0, b"stale")?;
    let files = std::slice::from_ref(&output);
    assert!(prepare::early::publish(files, true).is_err());
    assert_eq!(fs::read(&output.0)?, b"stale");
    prepare::early::publish(files, false)?;
    prepare::early::publish(files, true)?;
    assert_eq!(
        fs::read(&output.0)?,
        fs::read(root().join(RECEIPT).with_file_name("SH002-STUDIO.json"))?
    );
    let original = fs::read_to_string(&resource)?;
    let (before, native) = original.split_once("\n[nativeDesign]\n").ok_or("section")?;
    let modified = format!(
        "{before}\n[nativeDesign]\n{}",
        native.replacen("\"emissive\" = false", "\"emissive\" = true", 1)
    );
    for value in [
        modified,
        original.replacen("SH002", "SH003", 1),
        original.replacen(
            "appearanceLicense = \"MIT\"",
            "appearanceLicense = \"other\"",
            1,
        ),
    ] {
        assert_ne!(original, value);
        fs::write(&resource, &value)?;
        assert!(rebuild(&base, &path).is_err());
        receipt["resourceSHA256"] = json!(sha(value.as_bytes()));
        fs::write(&path, serde_json::to_vec(&receipt)?)?;
        assert!(rebuild(&base, &path).is_err());
    }
    Ok(())
}
#[cfg(unix)]
#[test]
fn redirects_never_read_or_publish_external_files() -> Result<()> {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?;
    let path = copy(&base, RECEIPT)?;
    let resource = copy(&base, SOURCE)?;
    let out = path.with_file_name("SH002-STUDIO.json");
    let external = base.join("external");
    fs::write(&external, b"untouched")?;
    symlink(&external, &out)?;
    for check in [false, true] {
        assert!(prepare::early::publish(&[rebuild(&base, &path)?], check).is_err());
    }
    assert_eq!(fs::read(&external)?, b"untouched");
    assert!(out.is_symlink());
    fs::remove_file(&out)?;
    for item in [
        &path,
        &resource,
        path.parent().ok_or("manifest")?,
        resource.parent().ok_or("source")?,
    ] {
        let moved = base.join("moved");
        fs::rename(item, &moved)?;
        symlink(&moved, item)?;
        assert!(rebuild(&base, &path).is_err());
        assert!(!out.exists());
        fs::remove_file(item)?;
        fs::rename(moved, item)?;
    }
    Ok(())
}
#[test]
fn changed_calibration_archive_and_palette_refuse() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let base = temp.path().canonicalize()?;
    for key in ["sh103", "sh156"] {
        let r = &registry()?[key.to_uppercase()];
        let folder = base.join("assets/fleet").join(key);
        let mut receipt = Value::Null;
        if key == "sh156" {
            let file = copy(
                &base,
                &format!("integration/{}/SOURCE.json", string(&r["folder"])?),
            )?;
            receipt = serde_json::from_slice(&fs::read(file)?)?;
            copy(&base, "assets/fleet/sh156/engineering.json")?;
        }
        for f in [
            "resource.toml",
            "native-export.json",
            "LICENSE",
            "contract.toml",
        ] {
            copy(&base, &format!("assets/fleet/{key}/{f}"))?;
        }
        let id = key.to_uppercase();
        for f in if key == "sh156" {
            vec!["engineering.json", "native-export.json"]
        } else {
            vec!["native-export.json"]
        } {
            let file = folder.join(f);
            let raw = fs::read(&file)?;
            let mut doc: Value = serde_json::from_slice(&raw)?;
            if f == "engineering.json" {
                doc["metresPerSourceUnit"] = json!(1)
            } else {
                doc["nativeDesign"]["vertices"][0][0] = json!(12345)
            }
            let changed = serde_json::to_vec(&doc)?;
            fs::write(&file, &changed)?;
            assert!(load(&folder, &id, r, &receipt).is_err());
            let mut updated = receipt.clone();
            updated["inputs"][f]["sha256"] = json!(sha(&changed));
            assert!(load(&folder, &id, r, &updated).is_err());
            fs::write(&file, raw)?;
        }
        for field in ["materials", "appearanceLicense"] {
            let mut art = load(&folder, &id, r, &receipt)?;
            art.source["nativeDesign"][field] = Value::Null;
            assert!(package(&id, r, art).is_err())
        }
    }
    Ok(())
}
