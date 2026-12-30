use super::*;
#[test]
fn original_geometry_and_station_witness() -> Result<()> {
    let fleet = root().join("assets/fleet");
    let textures = fleet.join("sh001");
    for id in ["sh008", "sh009"] {
        let base = fleet.join(id);
        let outputs = rebuild(id, &base, &textures)?;
        compare(&base, &outputs, false)?;
        let resource = model(&fs::read(base.join("resource.toml"))?)?;
        let counts = visuals::verify(&outputs["visual.bin"], &resource["design"])?;
        let dir = root().join("integration");
        if id == "sh009" {
            assert_eq!(counts, [1356, 0, 2176, 0]);
            assert_eq!(
                outputs[SLOTS].iter().copied().collect::<BTreeSet<_>>(),
                (0..73).collect()
            );
            assert!(
                array(&resource["design"]["textures"])?
                    .iter()
                    .all(|t| t["repeat"] == true)
            );
            let report = parse(&outputs["VISUAL-PROVENANCE.json"])?;
            assert_eq!(report["visual"]["emissiveFaces"], 184);
            assert_eq!(
                pretty(&station::report(&outputs)?)?,
                fs::read(dir.join("sh009-goshawk-mk2/SH009-FIXTURE-RESULT.json"))?
            );
        } else {
            let folder = dir.join("sh008-goshawk");
            assert_eq!(
                sha(&fs::read(folder.join("SH028-LIP-WITNESS.json"))?),
                parse(&fs::read(folder.join("CRITERIA.json"))?)?["stationSlice"]["witnessSha256"]
            );
        }
    }
    Ok(())
}
#[test]
fn production_and_read_only_check_reject_every_mutated_stream() -> Result<()> {
    let fleet = root().join("assets/fleet");
    let textures = fleet.join("sh001");
    let policy = parse(include_bytes!("sources.json"))?;
    for id in ["sh008", "sh009"] {
        let base = fleet.join(id);
        let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let dir = tmp.path();
        let specs = policy[id].as_object().ok_or("missing inputs")?;
        for k in specs.keys() {
            fs::copy(base.join(k), dir.join(k))?;
        }
        for k in specs.keys() {
            let mut raw = fs::read(base.join(k))?;
            raw[0] ^= 1;
            fs::write(dir.join(k), &raw)?;
            assert!(rebuild(id, dir, &textures).is_err());
            fs::copy(base.join(k), dir.join(k))?;
        }
        let generated = rebuild(id, dir, &textures)?;
        compare(dir, &generated, true)?;
        compare(dir, &generated, false)?;
        for (k, bytes) in &generated {
            assert_eq!(bytes, &fs::read(base.join(k))?);
            let path = dir.join(k);
            for i in [if k == VERT { 16 } else { 0 }, bytes.len() - 1] {
                let mut corrupted = bytes.clone();
                corrupted[i] ^= 1;
                fs::write(&path, &corrupted)?;
                assert!(compare(dir, &generated, false).is_err());
                assert_eq!(fs::read(&path)?, corrupted);
                fs::write(&path, bytes)?;
            }
        }
    }
    Ok(())
}
#[test]
fn corrupt_texture_and_manifest_refuse() -> Result<()> {
    let fleet = root().join("assets/fleet");
    let tmp = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let dir = tmp.path();
    let manifest = dir.join("TEXTURE-SOURCE.json");
    fs::copy(fleet.join("sh001/TEXTURE-SOURCE.json"), &manifest)?;
    fs::write(dir.join("l337-patrol-diffuse.rgba"), b"broken")?;
    let check = || rebuild("sh009", &fleet.join("sh009"), dir);
    assert!(check().is_err());
    fs::write(manifest, b"{}")?;
    assert!(check().is_err());
    Ok(())
}
