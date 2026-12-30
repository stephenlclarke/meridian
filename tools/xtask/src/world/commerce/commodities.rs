use super::*;
use std::collections::BTreeSet;
const COUNT: usize = 17;
pub(super) fn semantics(raw: &Files, pins: &Value) -> Result<(Vec<String>, [u8; COUNT])> {
    for (k, v) in fields(&pins["tradeWitnesses"])? {
        if !source(raw, k)?.contains(string(v)?) {
            return Err(format!("missing {k} witness").into());
        }
    }
    if !source(raw, "sellable")?.contains("- reservedNavigationTradeCargo(index)") {
        return Err("missing reservation exclusion".into());
    }
    let pattern =
        Regex::new(r"(?s)public enum CommodityIdentity:[^{]+\{\s*case (.*?)\n  public var unit:")?;
    let cases = pattern
        .captures(source(raw, "identities")?)
        .ok_or("missing identities")?;
    let names: Vec<_> = cases[1]
        .replace('\n', "")
        .split(',')
        .map(|v| v.trim().to_owned())
        .collect();
    if names.iter().collect::<BTreeSet<_>>().len() != COUNT
        || names.len() != COUNT
        || names
            .iter()
            .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphabetic()))
    {
        return Err("invalid commodity identity".into());
    }
    let re = Regex::new(
        r"commander\.legal \|= commander\.cargo\[(\d+)\] \+ (\d+) \* commander\.cargo\[(\d+)\] \+ commander\.cargo\[(\d+)\]",
    )?;
    let v = re
        .captures(source(raw, "game")?)
        .ok_or("missing departure rule")?;
    let mut weights = [0; COUNT];
    for (i, w) in [(1, 1), (3, v[2].parse::<u8>()?), (4, 1)] {
        let slot = weights
            .get_mut(v[i].parse::<usize>()?)
            .ok_or("unknown cargo")?;
        if *slot != 0 || w == 0 {
            return Err("duplicate or zero legality".into());
        }
        *slot = w;
    }
    Ok((names, weights))
}
fn ordered(rows: &Value) -> Result<Vec<&Value>> {
    let rows = array(rows)?;
    if rows.len() != COUNT {
        return Err("wrong commodity count".into());
    }
    (0..COUNT)
        .map(|id| unique(rows.iter().filter(|r| r["index"] == id)))
        .collect()
}
pub(super) fn catalogue(
    doc: &Value,
    weights: &[u8; COUNT],
    manifest: &mut Value,
) -> Result<Vec<u8>> {
    if doc["version"] != VERSION {
        return Err("version mismatch".into());
    }
    let units = json!({"t":0,"kg":1,"g":2});
    let rows = ordered(&doc["commodities"])?;
    let mut data = b"MCOM0001\x11\x00".to_vec();
    for (id, r) in rows.iter().enumerate() {
        let name = text(&r["name"])?;
        let sector = text(&r["sector"])?;
        let tag = bounded(&units[string(&r["unit"])?], 2)?;
        let price = num(&r["basePriceCR"])?;
        let volatility = num(&r["volatility"])?;
        if fields(r)?.len() != 8 || price < 0.0 || volatility < 0.0 {
            return Err("invalid definition".into());
        }
        data.extend([id as u8, tag as u8, weights[id], name.len() as u8]);
        data.extend(name);
        data.push(sector.len() as u8);
        data.extend(sector);
        data.extend(price.to_le_bytes());
        data.extend(bounded(&r["targetStock"], MAX_STOCK)?.to_le_bytes());
        data.extend((bounded(&r["technology"], 65535)? as u16).to_le_bytes());
        data.extend(volatility.to_le_bytes());
    }
    let order = array(&doc["commodities"])?
        .iter()
        .map(|r| Ok(bounded(&r["index"], 16)? as u8))
        .collect::<Result<Vec<u8>>>()?;
    data.extend(&order);
    manifest["definitions"] = json!(rows);
    manifest["displayOrder"] = json!(order);
    manifest["nativeUnits"] = units;
    Ok(data)
}
pub(super) fn quotes(doc: &Value, m: &mut Value) -> Result<Vec<u8>> {
    let mut data = b"MMKT0002\x03\x00\x11\x00".to_vec();
    let mut selected = vec![];
    for system in SITES {
        let state = market(doc, system)?;
        if state["key"] != format!("G01-S{system:03}") {
            return Err("foreign market".into());
        }
        let rows = ordered(&state["quotes"])?;
        data.extend(system.to_le_bytes());
        for (id, q) in rows.iter().enumerate() {
            let def = &m["definitions"][id];
            if fields(q)?.len() != 10
                || q["name"] != def["name"]
                || q["unit"] != def["unit"]
                || q["system"] != system
                || q["worldVersion"] != VERSION
            {
                return Err("invalid market quote".into());
            }
            let ask = bounded(&q["askTenthsCR"], u32::MAX.into())?;
            let bid = bounded(&q["bidTenthsCR"], ask)?;
            data.push(id as u8);
            data.extend((ask as u32).to_le_bytes());
            data.extend((bid as u32).to_le_bytes());
            for key in ["stock", "targetStock", "epoch"] {
                data.extend(
                    bounded(&q[key], if key == "epoch" { u64::MAX } else { MAX_STOCK })?
                        .to_le_bytes(),
                );
            }
        }
        selected.push(json!({"galaxy":0,"system":system,"quotes":rows}));
    }
    m["markets"] = json!(selected);
    Ok(data)
}
pub(super) fn encode(raw: &Files, spec: &Value, m: &mut Value) -> Result<Files> {
    let original: Value = serde_json::from_slice(&raw["manifest"])?;
    let doc = markets(&raw["markets"], &original)?;
    let (names, weights) = semantics(raw, spec)?;
    m["definitions"] = Value::Null;
    m["nativeIdentityCases"] = json!(names);
    let catalogue = catalogue(&model(&raw["authoring"])?, &weights, m)?;
    m["departureLegalWeights"] = json!(weights);
    let market_bytes = quotes(&doc, m)?;
    let mut outputs = Files::new();
    for (name, bytes) in [
        ("commodities.catalogue", catalogue),
        ("g01-commodities.markets", market_bytes),
    ] {
        m["outputs"][name] = json!({"sha256":sha(&bytes),"bytes":bytes.len()});
        outputs.insert(name.to_owned(), bytes);
    }
    for k in [
        "catalogueFormat",
        "marketFormat",
        "semantics",
        "originalAuthoring",
    ] {
        m[k] = spec["commoditiesSpec"][k].clone()
    }
    m["semantics"]["quantityBound"] = json!(MAX_STOCK);
    m["sourceDescriptiveStatuses"] = original
        .get("sourceDescriptiveStatuses")
        .ok_or("missing status")?
        .clone();
    Ok(outputs)
}
