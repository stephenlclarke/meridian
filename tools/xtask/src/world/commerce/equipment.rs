use super::*;
pub(super) fn witnesses(raw: &Files, spec: &Value) -> Result<Value> {
    let mut records = json!({});
    for (key, terms) in fields(&spec["witnesses"])? {
        let src = source(raw, key)?;
        let mut found = vec![];
        for term in array(terms)? {
            let (before, _) = src
                .split_once(string(term)?)
                .ok_or_else(|| format!("missing {key} witness"))?;
            found.push(json!({"line":1+before.matches('\n').count(),"text":term}));
        }
        records[key] = json!(found);
    }
    Ok(records)
}
fn positive(v: &Value, max: u64) -> Result<u64> {
    let n = bounded(v, max)?;
    if n == 0 {
        return Err("zero capacity or technology".into());
    }
    Ok(n)
}
fn select<'a>(rows: &'a Value, k: &str, value: &str) -> Result<&'a Value> {
    unique(array(rows)?.iter().filter(|r| r[k] == value))
}
pub(super) fn definition(doc: &Value, game: &str) -> Result<Value> {
    let item = select(&doc["equipment"], "id", "cargo-bay")?;
    if doc["version"] != VERSION || fields(item)?.len() != 4 || item["name"] != "Large Cargo Bay" {
        return Err("changed cargo bay".into());
    }
    let cr = num(&item["priceCR"])?;
    let price = (cr * 10.0) as u32;
    let tl = positive(&item["technology"], 255)?;
    let regex =
        Regex::new(r#"\.init\(name: "Large Cargo Bay", price: (\d+), technology: (\d+)\)"#)?;
    let mut matches = regex.captures_iter(game);
    let c = matches.next().ok_or("missing runtime price")?;
    if price == 0
        || f64::from(price) / 10.0 != cr
        || matches.next().is_some()
        || c[1].parse::<u32>()? != price
        || c[2].parse::<u64>()? != tl - 1
    {
        return Err("runtime price or technology differs".into());
    }
    Ok(
        json!({"id":"cargo-bay","name":"Large Cargo Bay","family":"utility-cargoExpansion","slot":"utility.cargoExpansion","hull":"SH025","priceTenthsCR":price,"requiredTechnologyLevel":tl}),
    )
}
pub(super) fn capacity(
    d: &mut Value,
    ship: &Value,
    r3: &Value,
    fleet: &str,
    hash: &str,
) -> Result<()> {
    let fit = &r3["fitting"];
    if ship["id"] != "SH025"
        || r3["id"] != "SH025"
        || r3["schema"] != "l337.fleet-design/2"
        || fit["roleKitIncludedInBareHull"] != false
    {
        return Err("wrong hull fitting".into());
    }
    let fields = &select(&ship["profiles"], "group", "project-refit-v1")?["fields"];
    let block = fleet
        .split_once("private static let sh025:")
        .and_then(|(_, s)| s.split_once("private static let sh026:"))
        .map(|(s, _)| s)
        .filter(|s| s.contains(hash))
        .ok_or("missing runtime fitting")?;
    let game = &ship["game"];
    let perf = &r3["performance"];
    for (name, v, original, swift, key) in [
        (
            "baseHoldTonnes",
            &game["cargo"],
            &perf["cargoTonnes"],
            "cargo",
            None,
        ),
        (
            "extraHoldTonnes",
            &game["cargoExpansion"],
            &perf["cargoExpansionTonnes"],
            "cargoExpansion",
            Some("cargo_expansion_tonnes"),
        ),
        (
            "utilityMounts",
            &fit["utilityMounts"],
            &fit["utilityMounts"],
            "utilityMounts",
            None,
        ),
        (
            "equipmentBudgetUnits",
            &fit["equipmentBudgetUnits"],
            &fit["equipmentBudgetUnits"],
            "equipmentUnits",
            Some("equipment_capacity_units"),
        ),
    ] {
        let n = positive(v, if name == "utilityMounts" { 255 } else { 65535 })?;
        let re = Regex::new(&format!(r"\b{swift}: (\d+)"))?;
        if num(original)? != n as f64
            || re
                .captures_iter(block)
                .map(|c| c[1].to_owned())
                .ne([n.to_string()])
        {
            return Err(format!("mismatched {name}").into());
        }
        if let Some(k) = key
            && num(&select(fields, "key", k)?["number"])? != n as f64
        {
            return Err("wrong profile capacity".into());
        }
        d[name] = json!(n);
    }
    if bounded(&d["baseHoldTonnes"], 65535)? + bounded(&d["extraHoldTonnes"], 65535)? > 65535 {
        return Err("hold overflow".into());
    }
    d["itemUtilityMountCost"] = json!(1);
    d["itemEquipmentUnitCost"] = json!(1);
    Ok(())
}
pub(super) fn sites(doc: &Value) -> Result<Vec<Value>> {
    if doc["version"] != VERSION || array(&doc["systems"])?.len() != 2048 {
        return Err("changed original worlds".into());
    }
    SITES.into_iter().zip(["Avenor","Renas","Lareria"]).map(|(n,name)|{
 let r=select(&doc["systems"],"key",&format!("G01-S{n:03}"))?;
 if r["galaxy"]!=0||r["system"]!=n||r["name"]!=name{return Err("wrong station".into())}
 Ok(json!({"galaxy":0,"system":n,"name":name,"technology":positive(&r["technology"],255)?}))
 }).collect()
}
pub(super) fn binary(d: &Value, sites: &[Value]) -> Result<Vec<u8>> {
    let mut data = b"MEQP0001".to_vec();
    for (k, width) in [
        ("priceTenthsCR", 4),
        ("requiredTechnologyLevel", 1),
        ("baseHoldTonnes", 2),
        ("extraHoldTonnes", 2),
        ("utilityMounts", 1),
        ("equipmentBudgetUnits", 2),
        ("itemUtilityMountCost", 1),
        ("itemEquipmentUnitCost", 1),
    ] {
        data.extend(&positive(&d[k], (1 << (8 * width)) - 1)?.to_le_bytes()[..width]);
    }
    for k in ["id", "name", "family", "slot", "hull"] {
        let b = text(&d[k])?;
        data.push(b.len() as u8);
        data.extend(b);
    }
    data.push(sites.len().try_into()?);
    for s in sites {
        data.extend((bounded(&s["system"], 255)? as u16).to_le_bytes());
        data.push(positive(&s["technology"], 255)? as u8);
    }
    Ok(data)
}
pub(super) fn encode(raw: &Files, spec: &Value, m: &mut Value) -> Result<Files> {
    let evidence = witnesses(raw, spec)?;
    let mut d = definition(&model(&raw["authoring"])?, source(raw, "game")?)?;
    let r3 = model(&raw["r3"])?;
    capacity(
        &mut d,
        &model(&raw["ship"])?,
        &r3,
        source(raw, "fleet")?,
        string(&spec["equipment"]["r3"][1])?,
    )?;
    let sites = sites(&serde_json::from_slice(&raw["worlds"])?)?;
    let data = binary(&d, &sites)?;
    m["definition"] = d.clone();
    m["sites"] = json!(sites);
    m["sourceWitnesses"] = evidence;
    m["output"] = json!("assets/legacy/sh025-cargo-bay.equipment");
    m["outputBytes"] = json!(data.len());
    m["outputSHA256"] = json!(sha(&data));
    for key in ["format", "starterAdmission", "semantics", "origin"] {
        m[key] = spec["equipmentSpec"][key].clone()
    }
    m["starterAdmission"]["limits"] =
        json!({"equipmentUnits":d["equipmentBudgetUnits"],"utilityMounts":d["utilityMounts"]});
    m["origin"]["preservedR3DecisionStatus"] = r3
        .get("decisionStatus")
        .ok_or("missing decision status")?
        .clone();
    Ok(Files::from([("sh025-cargo-bay.equipment".into(), data)]))
}
