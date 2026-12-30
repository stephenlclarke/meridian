use super::*;
use std::{collections::BTreeSet, fs};
pub(super) fn installed(name: &str) -> Result<(Value, Vec<u8>)> {
    let m: Value = serde_json::from_slice(&fs::read(root().join("assets/legacy").join(name))?)?;
    let data = fs::read(root().join(string(&m["output"])?))?;
    assert_eq!(m["sourceRevision"], REV);
    assert_eq!(m["outputBytes"], data.len());
    assert_eq!(m["outputSHA256"], sha(&data));
    assert_eq!(m["notice"], NOTICE);
    assert!(root().join(NOTICE).is_file());
    Ok((m, data))
}
pub(super) fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N]> {
    let (value, rest) = bytes.split_first_chunk().ok_or("short record")?;
    *bytes = rest;
    Ok(*value)
}
#[test]
fn eight_catalogues_all_ids_coordinates_and_route_costs() -> Result<()> {
    let mut names = BTreeSet::new();
    for g in 0..8 {
        let label = format!("g{:02}", g + 1);
        let name = if g == 0 {
            "navigation-manifest.json".to_owned()
        } else {
            format!("{label}-navigation-manifest.json")
        };
        let (m, data) = installed(&name)?;
        assert_eq!(m["sourceSHA256"], inputs()?["worlds"][1]);
        assert_eq!(m["output"], format!("assets/legacy/{label}.navigation"));
        if g > 0 {
            assert_eq!(m["galaxy"], g)
        }
        let mut bytes = &data[..];
        assert_eq!(&take::<8>(&mut bytes)?, b"MNAV0001");
        assert_eq!(u16::from_le_bytes(take(&mut bytes)?), 256);
        let mut rows = vec![];
        for i in 0..256 {
            assert_eq!(u16::from_le_bytes(take(&mut bytes)?), i);
            let x = f64::from_le_bytes(take(&mut bytes)?);
            let y = f64::from_le_bytes(take(&mut bytes)?);
            let [n] = take(&mut bytes)?;
            let name = std::str::from_utf8(bytes.split_off(..usize::from(n)).ok_or("bad name")?)?;
            assert!(names.insert(name.to_string()));
            rows.push((name, x, y));
        }
        assert!(bytes.is_empty());
        if g == 0 {
            assert_eq!(rows[7], ("Avenor", 52.4955, 51.0662));
            assert_eq!(rows[185], ("Renas", 54.3368, 48.2497))
        }
        if g == 1 {
            assert_eq!(
                m["outputSHA256"],
                "6f9c58237f2d4d7defa95f674507537c95733bb14e25a3052112b67c65592f69"
            );
            for (i, expected) in [
                (120, ("Narargan", 28.9949, 23.0154)),
                (113, ("Garrivek", 29.7449, 24.7129)),
                (27, ("Torenran", 28.0646, 21.378)),
                (182, ("Haldator", 31.6581, 21.0572)),
                (34, ("Durenran", 27.7887, 26.7368)),
            ] {
                assert_eq!(rows[i], expected)
            }
            for (&[a, b], cost) in [120usize, 113, 27, 182, 34, 182, 113, 27, 120]
                .array_windows()
                .zip([19, 37, 36, 69, 69, 41, 37, 19])
            {
                let (_, x, y) = rows[a];
                let (_, xx, yy) = rows[b];
                assert_eq!(
                    ((x - xx).hypot(y - yy) * 10.).round_ties_even() as i32,
                    cost
                );
            }
        }
    }
    assert_eq!(names.len(), 2048);
    Ok(())
}
#[test]
fn all_exposures_and_invalid_catalogue_cases() -> Result<()> {
    let (m, raw) = installed("route-exposure-manifest.json")?;
    assert_eq!(m["sourceSHA256"], inputs()?["worlds"][1]);
    assert_eq!(raw.len(), 2570);
    assert_eq!(&raw[..10], b"MRISK001\0\x01");
    let mut rows = vec![];
    for (i, row) in raw[10..].as_chunks::<10>().0.iter().enumerate() {
        let mut bytes = &row[..];
        assert_eq!(usize::from(u16::from_le_bytes(take(&mut bytes)?)), i);
        let risk = f64::from_le_bytes(take(&mut bytes)?);
        assert!((0.0..=1.).contains(&risk));
        if i == 185 {
            assert_eq!(risk, 0.2)
        }
        rows.push(
            json!({"galaxy":0,"system":i,"hostileFraction":risk,"xLY":0,"yLY":1,"name":"Test"}),
        );
    }
    let source = json!({"systems":rows});
    assert_eq!(galaxy(&source, 0, true)?, raw);
    assert!(galaxy(&source, 8, false).is_err());
    for (key, val) in [
        ("system", json!(0)),
        ("hostileFraction", Value::Null),
        ("hostileFraction", json!(true)),
        ("hostileFraction", json!(-0.1)),
        ("hostileFraction", json!(1.1)),
        ("xLY", Value::Null),
        ("name", json!("")),
        ("name", json!("a".repeat(256))),
    ] {
        let mut changed = source.clone();
        changed["systems"][1][key] = val;
        assert!(galaxy(&changed, 0, key != "xLY" && key != "name").is_err())
    }
    Ok(())
}
#[test]
fn manifest_and_food_seeds() -> Result<()> {
    let (m, raw) = installed("station-services-manifest.json")?;
    assert_eq!(raw.len(), 64);
    assert_eq!(&raw[..10], b"MMKT0001\x03\0");
    let mut states = vec![];
    let mut bytes = &raw[10..];
    for (i, (id, ask, bid, stock)) in [
        (7, 226, 208, 128),
        (185, 216, 196, 112),
        (91, 202, 184, 138),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(u16::from_le_bytes(take(&mut bytes)?), id);
        assert_eq!(u32::from_le_bytes(take(&mut bytes)?), ask);
        assert_eq!(u32::from_le_bytes(take(&mut bytes)?), bid);
        assert_eq!(u64::from_le_bytes(take(&mut bytes)?), stock);
        let mut quotes = vec![m["selectedQuotes"][i].clone()];
        quotes.extend((1..17).map(|j| json!({"index":j})));
        states.push(json!({"galaxy":0,"system":id,"quotes":quotes}));
    }
    assert!(
        m["sourceDescriptiveStatuses"]
            .as_object()
            .ok_or("statuses")?
            .values()
            .all(|s| s
                .as_str()
                .is_some_and(|v| v.to_lowercase().contains("not installed")))
    );
    let pins = inputs()?;
    let mut doc = json!({"markets":states,"version":VERSION});
    let files = food(&doc, &m, &pins)?;
    assert_eq!(files["g01-food.markets"], raw);
    assert_eq!(files["station-services-manifest.json"], pretty(&m)?);
    for (field, v) in [
        ("index", json!(17)),
        ("unit", json!("kg")),
        ("name", json!("wrong")),
        ("epoch", json!(1)),
        ("system", json!(185)),
        ("worldVersion", json!("wrong")),
        ("bidTenthsCR", json!(-1)),
        ("bidTenthsCR", json!(227)),
        ("askTenthsCR", json!(1000001)),
        ("stock", json!(-1)),
        ("stock", json!(MAX_STOCK + 1)),
    ] {
        let mut changed = doc.clone();
        changed["markets"][0]["quotes"][0][field] = v;
        assert!(food(&changed, &m, &pins).is_err())
    }
    for delta in 0..5 {
        let mut changed = doc.clone();
        let states = changed["markets"].as_array_mut().ok_or("markets")?;
        match delta {
            0 => states[0]["galaxy"] = json!(1),
            1 => states.push(states[0].clone()),
            2 => {
                states[0]["quotes"].as_array_mut().ok_or("quotes")?.pop();
            }
            3 => states[0]["quotes"]
                .as_array_mut()
                .ok_or("quotes")?
                .push(json!({"index":17})),
            _ => states[0]["quotes"][1]["index"] = json!(0),
        }
        assert!(food(&changed, &m, &pins).is_err());
    }
    let q = &mut doc["markets"][0]["quotes"][0];
    q["stock"] = json!(MAX_STOCK);
    q["bidTenthsCR"] = json!(1000000);
    q["askTenthsCR"] = json!(1000000);
    food(&doc, &m, &pins)?;
    for v in 0..5 {
        let mut d = doc.clone();
        if v != 1 {
            d["markets"]
                .as_array_mut()
                .ok_or("markets")?
                .resize(2048, Value::Null)
        }
        if v == 2 {
            d["version"] = json!("other")
        }
        let data = serde_json::to_vec(&d)?;
        let mut binding = json!({"bytes":data.len(),"sha256":sha(&data)});
        if v == 3 {
            binding["bytes"] = json!(0)
        }
        if v == 4 {
            binding["sha256"] = json!("bad")
        }
        assert_eq!(markets(&data, &binding).is_ok(), v == 0)
    }
    Ok(())
}
#[test]
fn missing_and_unselected_originals_cannot_enter() -> Result<()> {
    assert!(Repository::open(&root().join("Cargo.toml")).is_err());
    let db = Repository::open(&root())?;
    for name in [
        "worlds",
        "manifest",
        "markets",
        "--output=unexpected",
        "../foreign",
    ] {
        assert!(original(&db, &inputs()?, name).is_err())
    }
    let pins = json!({"test":["Cargo.toml","wrong"]});
    assert_ne!(sha(&db.blob("HEAD", "Cargo.toml")?), pins["test"][1]);
    Ok(())
}
