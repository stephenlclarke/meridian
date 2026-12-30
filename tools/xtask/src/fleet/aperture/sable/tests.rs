use super::*;
fn dir() -> PathBuf {
    root().join("integration/sh012-sable-liner")
}
fn base() -> PathBuf {
    root().join("assets/fleet/sh012")
}
#[test]
fn replay() -> Result<()> {
    run(&["--check".into()])
}
#[test]
fn all_corners() -> Result<()> {
    let r = model(&fs::read(base().join("resource.toml"))?)?;
    let data = fs::read(base().join("visual.bin"))?;
    stream::header(&data, "SBLRVIZ1", [13488, 56])?;
    assert_eq!(visuals::verify(&data, &r["design"])?[3], 1240);
    let c: Value = serde_json::from_slice(&fs::read(dir().join("CRITERIA.json"))?)?;
    let maps = c["visual"]["sharedOriginalTextures"]
        .as_object()
        .ok_or("missing maps")?;
    assert_eq!(maps.len(), 3);
    for (name, h) in maps {
        stream::pin(&root().join(name), string(&h["sha256"])?)?;
    }
    Ok(())
}
#[test]
fn refuse_changed_bytes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().canonicalize()?;
    let spec: Value = serde_json::from_str(include_str!("pins.json"))?;
    for k in spec.as_object().ok_or("pins")?.keys() {
        fs::copy(base().join(k), path.join(k))?;
    }
    let mut flags = vec!["--assets".to_owned(), path.display().to_string()];
    run(&flags)?;
    flags.push("--check".into());
    run(&flags)?;
    fs::write(path.join("piece-indices.bin"), b"changed")?;
    assert!(run(&flags).is_err());
    fs::write(path.join("resource.toml"), b"changed")?;
    assert!(rebuild(&path).is_err());
    Ok(())
}
#[test]
fn station_and_rim() -> Result<()> {
    let v = compute("sh012")?;
    assert_eq!(document(&v)?, fs::read(dir().join("CONTACT-RESULT.json"))?);
    assert_eq!(v["openingMillimetres"], 829);
    assert_eq!(v["lipIntersection"]["fraction"], 0.5);
    Ok(())
}
#[test]
fn lip_outside_and_endpoint() -> Result<()> {
    let t = [[0., 0., 0.], [4., 0., 0.], [0., 4., 0.]].map(exact);
    for (x, z) in [(3., -1.), (1., 0.)] {
        assert!(contact::lip(&t, &exact([0., 1., 0.]), q(x)?, [q(1.)?, q(z)?]).is_err())
    }
    Ok(())
}
