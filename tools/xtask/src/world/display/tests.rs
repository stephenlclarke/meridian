use super::*;
fn fixture() -> Result<Files> {
    let rows:Vec<_>=(0..2048).map(|i|json!({"galaxy":i/256,"system":i%256,"name":format!("Fixture Ω{i}"),"xLY":-1.5,"yLY":3.0,"economyID":1,"economy":"Test","governmentID":2,"government":"Example","technology":3,"populationBillions":4.0,"productivityBillionCR":5.0,"radiusKM":6000,"ringed":false,"surface":"mixed","climate":"cool"})).collect();
    let mut calls = 0;
    let files = build(|p| {
        calls += 1;
        if p == WORLDS {
            return Ok(serde_json::to_vec(&json!({"systems":rows}))?);
        }
        if let Some(id) = p.strip_prefix("docs/fleet-design-v2/ships/SH") {
            let i = id.trim_end_matches(".toml").parse::<usize>()?;
            let kind = match i {
                1..=162 => "ship",
                163..=168 => "station",
                169 => "capsule",
                170 => "platform",
                171 => "other",
                _ => return Err("unselected".into()),
            };
            return Ok(format!(
                r#"id="SH{i:03}"
name="Example"
family="Test"
objectKind="{kind}"
classification="Example"
decisionStatus="Fixture"
[access]
playerFlyable=false
purchasePolicy="unavailable"
[performance]
speed=100
workTools=["mining","salvage"]
[performance.nested]
ignored=1
[fitting]
enabled=true
empty=[]
"#
            )
            .into_bytes());
        }
        Ok(p.as_bytes().to_vec())
    })?;
    assert_eq!(calls, 197);
    Ok(files)
}
#[test]
fn inventory_and_display() -> Result<()> {
    let dir = root().join(DISPLAY);
    let mut data = Files::new();
    for key in [
        "SOURCE.json",
        "data/specifications.tsv",
        "data/worlds.tsv",
        "data/objects.tsv",
    ] {
        data.insert(key.to_string(), fs::read(dir.join(key))?);
    }
    let report = validate(&data, &dir)?;
    assert_eq!(report["negativeOriginalCoordinatesPreserved"], true);
    if let Some(path) = std::env::var_os("MERIDIAN_DISPLAY_WORLDS") {
        assert_eq!(
            systems(&fs::read(path)?)?.as_bytes(),
            data["data/worlds.tsv"]
        )
    }
    let files = fixture()?;
    let report = validate(&files, &dir)?;
    assert_eq!(report["specificationFields"], 684);
    assert_eq!(files["ORIGINAL-L337-MIT.txt"], b"LICENSE");
    assert!(files["data/worlds.tsv"].starts_with("0\t0\tFixture Ω0\t-1.5\t".as_bytes()));
    let s = std::str::from_utf8(&files["data/specifications.tsv"])?;
    for text in [
        "SH001\tperformance\tworkTools\tmining, salvage\n",
        "SH001\tfitting\tenabled\ttrue\n",
        "SH001\tfitting\tempty\t[]\n",
    ] {
        assert!(s.contains(text))
    }
    assert!(!s.contains("nested"));
    for v in ["\t", "\r", "\n"] {
        assert!(display(&json!(v)).is_err())
    }
    assert!(systems(br#"{"systems":[]}"#).is_err());
    assert!(run(&[]).is_err());
    Ok(())
}
#[test]
fn inventory_rejects_rebound_tampering() -> Result<()> {
    let files = fixture()?;
    let dir = root().join(DISPLAY);
    for (k, from, to) in [
        ("worlds", "0\t0\t", "0\t1\t"),
        ("worlds", "-1.5", "nan"),
        ("worlds", "-1.5", "inf"),
        ("objects", "SH001", "SH999"),
        ("specifications", "SH001", "SH999"),
    ] {
        let key = format!("data/{k}.tsv");
        let mut bad = files.clone();
        let bytes = std::str::from_utf8(&files[&key])?
            .replacen(from, to, 1)
            .into_bytes();
        bad.insert(key.clone(), bytes.clone());
        assert!(validate(&bad, &dir).is_err());
        let mut m: Value = serde_json::from_slice(&files["SOURCE.json"])?;
        for pin in m["outputs"].as_array_mut().ok_or("list")? {
            if pin["path"] == key {
                *pin = record(&key, &bytes)
            }
        }
        bad.insert("SOURCE.json".into(), pretty(&m)?);
        assert!(validate(&bad, &dir).is_err());
    }
    let temp = tempfile::tempdir()?;
    let d = temp.path();
    fs::write(
        d.join("tests.rs"),
        "#[test] fn first() {} #[test] fn second() {}",
    )?;
    fs::write(
        d.join("INTEGRATION.json"),
        r#"{"authoredTests":["second","first"]}"#,
    )?;
    fs::write(d.join("README.md"), "[link](tests.rs)")?;
    assert!(validate(&files, d).is_err());
    fs::write(
        d.join("INTEGRATION.json"),
        r#"{"authoredTests":["first","second"]}"#,
    )?;
    assert_eq!(validate(&files, d)?["authoredRustTests"], 2);
    fs::write(d.join("README.md"), "[missing](missing.md)")?;
    assert!(validate(&files, d).is_err());
    let mut bad = files.clone();
    bad.insert(
        "SOURCE.json".into(),
        std::str::from_utf8(&files["SOURCE.json"])?
            .replace(REV, &"0".repeat(40))
            .into_bytes(),
    );
    assert!(validate(&bad, &dir).is_err());
    let temp = temp.path().canonicalize()?;
    let source = temp.join("SOURCE.json");
    fs::write(
        &source,
        std::str::from_utf8(&files["SOURCE.json"])?.replace("ScreenNavigation", "ScreenNavigatioN"),
    )?;
    assert!(publish(&[(source, files["SOURCE.json"].clone())], true).is_err());
    Ok(())
}
