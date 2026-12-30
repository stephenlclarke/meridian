use super::super::tests::{installed, take};
use super::*;
use std::fs;
fn sample() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("../sample.json"))?)
}
fn fixture(name: &str) -> Result<(Value, Files)> {
    let mut pins = spec()?;
    let mut raw = Files::new();
    for (k, s) in fields(&sample()?[name]["raw"])? {
        let b = string(s)?
            .replace("@systems@", &r#", {"key": "unselected"}"#.repeat(2045))
            .replace(
                "@markets@",
                &r#", {"galaxy": 7, "system": 255}"#.repeat(2045),
            )
            .into_bytes();
        pins[name][k][1] = json!(sha(&b));
        raw.insert(k.to_owned(), b);
    }
    Ok((pins, raw))
}
fn asset(n: &str) -> Result<Vec<u8>> {
    Ok(fs::read(root().join("assets/legacy").join(n))?)
}
fn verify(name: &str) -> Result<()> {
    let (pins, raw) = fixture(name)?;
    let outputs = convert(&pins, name, &raw)?;
    let temp = tempfile::tempdir()?;
    let mut paths = vec![];
    let expected = &sample()?[name]["outputs"];
    assert_eq!(outputs.len(), fields(expected)?.len());
    for (file, data) in outputs {
        assert_eq!(sha(&data), expected[&file], "{file}");
        if !file.ends_with(".json") {
            assert_eq!(data, asset(&file)?);
        }
        paths.push((temp.path().canonicalize()?.join(file), data));
    }
    publish(&paths, false)?;
    publish(&paths, true)?;
    for (file, bytes) in &paths {
        fs::write(file, b"wrong")?;
        assert!(publish(&paths, true).is_err());
        assert_eq!(fs::read(file)?, b"wrong");
        fs::write(file, bytes)?;
    }
    for k in raw.keys() {
        let mut bad = raw.clone();
        bad.remove(k);
        assert!(convert(&pins, name, &bad).is_err());
        bad.insert(k.clone(), vec![]);
        assert!(convert(&pins, name, &bad).is_err());
    }
    assert!(convert(&spec()?, name, &raw).is_err());
    Ok(())
}
#[test]
fn commodity_bytes() -> Result<()> {
    verify("commodities")
}
#[test]
fn equipment_bytes() -> Result<()> {
    verify("equipment")
}
#[test]
fn origin_pins() -> Result<()> {
    let audit = asset("original-economy-origin.json")?;
    assert_eq!(
        serde_json::from_slice::<Value>(&audit)?["sourceRevision"],
        REV
    );
    for (name, file, origin, key) in [
        (
            "commodities",
            "commodity-content-manifest.json",
            "originalAuthoring",
            "auditReceiptSHA256",
        ),
        (
            "equipment",
            "equipment-content-manifest.json",
            "origin",
            "equipmentBudgetsAuditSHA256",
        ),
    ] {
        let m: Value = serde_json::from_slice(&asset(file)?)?;
        assert_eq!(m[origin][key], sha(&audit));
        assert_eq!(m["sourceRevision"], REV);
        assert_eq!(m["sourceTree"], TREE);
        assert_eq!(m["notice"], NOTICE);
        assert!(root().join(NOTICE).is_file());
        for (k, v) in fields(&spec()?[name])? {
            assert_eq!(m["sources"][k]["path"], v[0]);
            assert_eq!(m["sources"][k]["sha256"], v[1]);
        }
    }
    Ok(())
}
fn string_field(b: &mut &[u8]) -> Result<String> {
    let [n] = take(b)?;
    let (s, rest) = b.split_at_checked(n.into()).ok_or("short name")?;
    *b = rest;
    Ok(std::str::from_utf8(s)?.into())
}
#[test]
fn independent_catalogue_and_markets() -> Result<()> {
    let m: Value = serde_json::from_slice(&asset("commodity-content-manifest.json")?)?;
    for (k, p) in fields(&m["outputs"])? {
        let bytes = asset(k)?;
        assert_eq!(p["bytes"], bytes.len());
        assert_eq!(p["sha256"], sha(&bytes));
    }
    let expected = sample()?;
    let mut b = &asset("commodities.catalogue")?[..];
    assert_eq!(&take::<10>(&mut b)?, b"MCOM0001\x11\0");
    for i in 0..17 {
        let [id, unit, legal] = take(&mut b)?;
        assert_eq!(id as usize, i);
        assert_eq!(
            unit,
            match i {
                13 | 14 => 1,
                15 => 2,
                _ => 0,
            }
        );
        assert_eq!(
            legal,
            match i {
                3 | 10 => 1,
                6 => 2,
                _ => 0,
            }
        );
        assert_eq!(expected["names"][i], string_field(&mut b)?);
        let row = &m["definitions"][i];
        assert_eq!(row["sector"], string_field(&mut b)?);
        assert_eq!(num(&row["basePriceCR"])?, f64::from_le_bytes(take(&mut b)?));
        assert_eq!(row["targetStock"], u64::from_le_bytes(take(&mut b)?));
        assert_eq!(row["technology"], u16::from_le_bytes(take(&mut b)?));
        assert_eq!(num(&row["volatility"])?, f64::from_le_bytes(take(&mut b)?));
    }
    assert_eq!(json!(b), expected["order"]);
    assert_eq!(m["nativeIdentityCases"][10], "firearms");
    assert_eq!(m["nativeIdentityCases"][15], "gemstones");
    assert_eq!(m["definitions"][16]["targetStock"], 4);
    let mut b = &asset("g01-commodities.markets")?[..];
    assert_eq!(b.len(), 1701);
    assert_eq!(&take::<12>(&mut b)?, b"MMKT0002\x03\0\x11\0");
    for site in SITES {
        assert_eq!(u16::from_le_bytes(take(&mut b)?), site);
        for i in 0..17 {
            assert_eq!(take::<1>(&mut b)?, [i as u8]);
            let a = u32::from_le_bytes(take(&mut b)?);
            let bid = u32::from_le_bytes(take(&mut b)?);
            let stock = u64::from_le_bytes(take(&mut b)?);
            let target = u64::from_le_bytes(take(&mut b)?);
            assert_eq!(
                json!([a, bid, stock, target]),
                expected["quotes"][site.to_string()][i]
            );
            assert_eq!(u64::from_le_bytes(take(&mut b)?), 0);
        }
    }
    assert!(b.is_empty());
    Ok(())
}
#[test]
fn independent_bay() -> Result<()> {
    let (meta, bytes) = installed("equipment-content-manifest.json")?;
    assert!(
        string(&meta["origin"]["preservedR3DecisionStatus"])?
            .contains("implementation-and-playtesting-pending")
    );
    assert_eq!(bytes.len(), 110);
    let mut previous = bytes[..107].to_vec();
    previous[100] = 2;
    assert_eq!(
        sha(&previous),
        "2e99546d65fec686e65275599c0ac529a17551655678fd65e4b794e74104b83d"
    );
    let mut b = bytes.as_slice();
    assert_eq!(&take::<8>(&mut b)?, b"MEQP0001");
    assert_eq!(u32::from_le_bytes(take(&mut b)?), 28000);
    assert_eq!(take::<10>(&mut b)?, [4, 92, 0, 35, 0, 3, 24, 0, 1, 1]);
    for s in [
        "cargo-bay",
        "Large Cargo Bay",
        "utility-cargoExpansion",
        "utility.cargoExpansion",
        "SH025",
    ] {
        assert_eq!(string_field(&mut b)?, s)
    }
    assert_eq!(b, [3, 7, 0, 12, 185, 0, 13, 91, 0, 14]);
    let r: Value = serde_json::from_slice(&fs::read(
        root().join("tools/fixtures/sh025-cargo-bay.reference.json"),
    )?)?;
    assert_eq!(r["sourceRevision"], REV);
    assert_eq!(meta["definition"], r["definition"]);
    assert_eq!(array(&r["starterItems"])?.len(), 8);
    for item in array(&r["starterItems"])? {
        assert_eq!(item["equipmentUnits"], 0);
        assert_eq!(item["utilityMounts"], 0)
    }
    for case in array(&r["budgetCases"])? {
        let cost = u64::from(case["bayFitted"] == true);
        assert_eq!(case["expectedEquipmentUnits"], cost);
        assert_eq!(case["expectedUtilityMounts"], cost);
        assert_eq!(case["expectedCapacityTonnes"], 92 + 35 * cost);
    }
    for case in array(&r["technologyCases"])? {
        assert_eq!(
            case["eligibleByTechnology"],
            bounded(&case["technology"], 255)? >= 4
        )
    }
    for c in array(&r["purchaseCases"])? {
        let credits = bounded(&c["creditsBefore"], u64::MAX)?;
        let allowed = credits >= 28000 && c["bayAlreadyOwned"] != true;
        assert_eq!(c["allowed"], allowed);
        assert_eq!(
            c["expectedCreditsAfter"],
            credits - 28000 * u64::from(allowed)
        );
        assert_eq!(c["expectedNewItems"], u64::from(allowed));
    }
    for c in array(&r["unfitCases"])? {
        let ok = bounded(&c["ordinaryTonnes"], 65535)?
            + bounded(&c["identifiedMissionTonnes"], 65535)?
            <= 92;
        assert_eq!(c["allowed"], ok);
        assert_eq!(c["expectedCapacityTonnes"], if ok { 92 } else { 127 });
    }
    let id = &r["identityCases"][0];
    assert_eq!(id["cashDelta"], 0);
    assert_eq!(id["itemsDelta"], 0);
    assert_eq!(id["capacitySequenceTonnes"], json!([127, 92, 127]));
    Ok(())
}
#[test]
fn definitions_and_quotes_refuse_bad_rows() -> Result<()> {
    let (pins, raw) = fixture("commodities")?;
    let mut m = json!({});
    let doc = model(&raw["authoring"])?;
    for (key, value) in [
        ("index", json!(true)),
        ("index", json!(99)),
        ("index", doc["commodities"][1]["index"].clone()),
        ("name", json!("")),
        ("unit", json!("tonne")),
        ("basePriceCR", Value::Null),
        ("volatility", json!(-1)),
        ("targetStock", json!(true)),
        ("permission", json!(true)),
    ] {
        let mut bad = doc.clone();
        bad["commodities"][0][key] = value;
        assert!(commodities::catalogue(&bad, &[0; 17], &mut m).is_err());
    }
    let (_, weights) = commodities::semantics(&raw, &pins)?;
    commodities::catalogue(&doc, &weights, &mut m)?;
    let manifest: Value = serde_json::from_slice(&raw["manifest"])?;
    let mut doc = markets(&raw["markets"], &manifest)?;
    assert!(
        markets(
            &raw["markets"],
            &json!({"bytes":0,"sha256":manifest["sha256"]})
        )
        .is_err()
    );
    for (key, value) in [
        ("index", json!(true)),
        ("index", json!(1)),
        ("unit", json!("kg")),
        ("name", json!("invented")),
        ("askTenthsCR", json!(0)),
        ("stock", json!(-1)),
        ("stock", json!(true)),
        ("stock", json!(MAX_STOCK + 1)),
        ("epoch", json!(18446744073709551616.0)),
    ] {
        let mut bad = doc.clone();
        bad["markets"][0]["quotes"][0][key] = value;
        assert!(commodities::quotes(&bad, &mut m).is_err());
    }
    for (k, v) in [
        ("key", json!("G02-S007")),
        ("system", json!(8)),
        ("galaxy", json!(false)),
    ] {
        let mut bad = doc.clone();
        bad["markets"][0][k] = v;
        assert!(commodities::quotes(&bad, &mut m).is_err());
    }
    doc["markets"][0]["quotes"]
        .as_array_mut()
        .ok_or("rows")?
        .reverse();
    assert_eq!(
        commodities::quotes(&doc, &mut m)?,
        asset("g01-commodities.markets")?
    );
    for k in [
        "identities",
        "game",
        "cargo",
        "sellable",
        "display",
        "reservations",
    ] {
        let mut bad = raw.clone();
        bad.insert(k.into(), b"unsupported".to_vec());
        assert!(commodities::semantics(&bad, &pins).is_err());
    }
    Ok(())
}
#[test]
fn price_fit_and_profile_must_agree() -> Result<()> {
    use equipment::*;
    let (_, raw) = fixture("equipment")?;
    let doc = model(&raw["authoring"])?;
    let game = source(&raw, "game")?;
    for (key, v) in [
        ("priceCR", json!(true)),
        ("priceCR", json!(2800.01)),
        ("priceCR", Value::Null),
        ("priceCR", json!(-1)),
        ("priceCR", json!(4294967296u64)),
        ("technology", json!(true)),
        ("name", json!("Replacement Bay")),
    ] {
        let mut bad = doc.clone();
        bad["equipment"][0][key] = v;
        assert!(definition(&bad, game).is_err());
    }
    for broken in [
        game.replace("28000", "4000"),
        game.replace("technology: 3", "technology: 4"),
        game.repeat(2),
    ] {
        assert!(definition(&doc, &broken).is_err())
    }
    let mut duplicate = doc.clone();
    duplicate["equipment"]
        .as_array_mut()
        .ok_or("items")?
        .push(doc["equipment"][0].clone());
    assert!(definition(&duplicate, game).is_err());
    let mut d = definition(&doc, game)?;
    let ship = model(&raw["ship"])?;
    let r3 = model(&raw["r3"])?;
    let fleet = source(&raw, "fleet")?;
    let hash = sha(&raw["r3"]);
    for (k, v) in [
        ("cargoExpansion", json!(0)),
        ("cargo", json!(true)),
        ("cargo", json!(91)),
    ] {
        let mut bad = ship.clone();
        bad["game"][k] = v;
        assert!(capacity(&mut d, &bad, &r3, fleet, &hash).is_err())
    }
    let mut bad = ship.clone();
    bad["profiles"][0]["fields"][0]["number"] = json!(36);
    assert!(capacity(&mut d, &bad, &r3, fleet, &hash).is_err());
    for (k, v) in [
        ("roleKitIncludedInBareHull", json!(true)),
        ("utilityMounts", json!(0)),
    ] {
        let mut bad = r3.clone();
        bad["fitting"][k] = v;
        assert!(capacity(&mut d, &ship, &bad, fleet, &hash).is_err())
    }
    assert!(capacity(&mut d, &ship, &r3, "unbound", &hash).is_err());
    capacity(&mut d, &ship, &r3, fleet, &hash)?;
    d["name"] = json!("x".repeat(256));
    assert!(binary(&d, &[]).is_err());
    Ok(())
}
#[test]
fn selected_sites_and_witness_lines() -> Result<()> {
    let (pins, raw) = fixture("equipment")?;
    let doc: Value = serde_json::from_slice(&raw["worlds"])?;
    for (k, v) in [
        ("key", json!("G02-S007")),
        ("galaxy", json!(false)),
        ("system", json!(true)),
        ("name", json!("Foreign station")),
        ("technology", json!(true)),
        ("technology", json!(0)),
    ] {
        let mut bad = doc.clone();
        bad["systems"][0][k] = v;
        assert!(equipment::sites(&bad).is_err());
    }
    let mut bad = doc.clone();
    bad["systems"][2] = doc["systems"][0].clone();
    assert!(equipment::sites(&bad).is_err());
    for (k, lines) in fields(&equipment::witnesses(&raw, &pins)?)? {
        for witness in array(lines)? {
            let line = bounded(&witness["line"], 65535)? as usize;
            assert!(
                source(&raw, k)?
                    .lines()
                    .nth(line - 1)
                    .ok_or("missing line")?
                    .contains(string(&witness["text"])?)
            );
        }
        let mut bad = raw.clone();
        bad.insert(k.clone(), b"unsupported".to_vec());
        assert!(equipment::witnesses(&bad, &pins).is_err());
    }
    Ok(())
}
