use super::*;
fn base() -> PathBuf {
    root().join("assets/fleet/sh039")
}
fn dir() -> PathBuf {
    root().join("integration/sh039-vulture-mk3")
}
#[test]
fn original_and_candidate_streams() -> Result<()> {
    let outputs = files(&base(), &dir())?;
    assert_eq!(outputs.len(), 12);
    publish(&outputs, true)
}
#[test]
fn calibrated_original_above_cap() -> Result<()> {
    let o = read_json(&dir().join(ORIGINAL))?;
    let c = read_json(&dir().join(CANDIDATE))?;
    assert_eq!(o["metresPerUnit"], 6000. / 611.);
    assert_eq!(o["detail"], c["detail"]);
    assert_eq!(array(&o["native"]["triangles"])?.len(), 3016);
    assert_eq!(array(&c["native"]["triangles"])?.len(), 508);
    assert_eq!(c["flight"]["maxSpeed"], 52.5);
    assert!(o["engineering"].is_null() && c["engineering"].is_null());
    Ok(())
}
#[test]
fn retained_component_vertices() -> Result<()> {
    let data = read_json(&base().join("DERIVED-NATIVE.json"))?;
    let o = read_json(&dir().join(ORIGINAL))?;
    assert_eq!(array(&data["parts"])?.len(), 13);
    let indices = array(&data["sourceVertexIndices"])?;
    assert_eq!(indices.len(), 274);
    for (i, slot) in indices.iter().enumerate() {
        for key in ["vertices", "groups"] {
            assert_eq!(data[key][i], o["native"][key][index(slot)?]);
        }
    }
    Ok(())
}
#[test]
fn first_hits_and_openings() -> Result<()> {
    let data = read_json(&dir().join(WITNESS))?;
    for (i, mm) in [0.271, 0.271, 0.173].iter().enumerate() {
        for key in ["originalNetMetres", "candidateNetMetres"] {
            assert_eq!(data["openings"][i][key], *mm)
        }
    }
    for (i, faces) in [[89, 53, 29], [2671, 1287, 329], [5919, 2331, 425]]
        .into_iter()
        .enumerate()
    {
        for (key, id) in ["detailed", "archivedNative", "derivedNative"]
            .into_iter()
            .zip(faces)
        {
            let h = &data["contacts"][i][key];
            assert_eq!(h["face"], id);
            assert!(point(&h["barycentric"])?.iter().all(|&x| x > 0.));
        }
    }
    Ok(())
}
#[test]
fn reject_tampered_archive() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let spec = parse(include_bytes!("source.json"))?;
    for k in spec["pins"].as_object().ok_or("pins")?.keys() {
        fs::copy(base().join(k), tmp.path().join(k))?;
    }
    source(tmp.path(), &spec)?;
    fs::write(tmp.path().join("native-export.json"), b"changed")?;
    assert!(source(tmp.path(), &spec).is_err());
    Ok(())
}
#[test]
fn exact_lip_crossing() -> Result<()> {
    let s = station::verify(&base())?;
    assert_eq!(document(&s)?, fs::read(dir().join("STATION-RESULT.json"))?);
    assert_eq!(s["lipCrossing"]["derivedNativeVertex"], 72);
    for k in ["original", "candidate"] {
        assert_eq!(s["unions"][k]["aligned"]["netMillimetres"], 43099);
        assert_eq!(s["unions"][k]["offsetStart"]["netMillimetres"], 1420);
    }
    Ok(())
}
#[test]
fn generator_refuses_changed_output() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().canonicalize()?;
    let mut list = files(&base(), &dir())?;
    for (p, _) in &mut list {
        *p = path.join(p.file_name().ok_or("filename")?)
    }
    publish(&list, false)?;
    publish(&list, true)?;
    fs::write(path.join("PIECES.json"), b"changed")?;
    assert!(publish(&list, true).is_err());
    Ok(())
}
