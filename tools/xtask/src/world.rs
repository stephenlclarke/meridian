//! Fixed original world inputs. Author all selected outputs before publishing any file.
mod commerce;
mod display;
mod effects;
use super::*;
use crate::{
    fleet::{prepare::early::publish, sha},
    local::Repository,
};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf};
#[cfg(test)]
mod tests;
const REV: &str = "a11fe16924d87d06021816f9037952afcbac08db";
const NOTICE: &str = "assets/legacy/Elite-L337-MIT.txt";
const VERSION: &str = "l337-world-1";
const MAX_STOCK: u64 = i64::MAX as u64 / 17;
const SITES: [u16; 3] = [7, 185, 91];
type Files = BTreeMap<String, Vec<u8>>;
fn inputs() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("world/inputs.json"))?)
}
fn original(db: &Repository, pins: &Value, key: &str) -> Result<Vec<u8>> {
    let pin = &pins[key];
    let raw = db.blob(REV, string(&pin[0])?)?;
    if sha(&raw) != pin[1] {
        return Err(format!("changed original {key}").into());
    }
    Ok(raw)
}
fn pretty(doc: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(doc)?;
    bytes.push(b'\n');
    Ok(bytes)
}
fn text(value: &Value) -> Result<&[u8]> {
    let data = string(value)?.as_bytes();
    if data.is_empty() || data.len() > 255 {
        return Err("invalid name length".into());
    }
    Ok(data)
}
fn bounded(value: &Value, max: u64) -> Result<u64> {
    value
        .as_u64()
        .filter(|n| *n <= max)
        .ok_or_else(|| "unsigned integer outside bound".into())
}
fn galaxy(catalogue: &Value, g: usize, risk: bool) -> Result<Vec<u8>> {
    if g >= 8 || risk && g != 0 {
        return Err("unsupported galaxy".into());
    }
    let mut out = if risk {
        b"MRISK001".to_vec()
    } else {
        b"MNAV0001".to_vec()
    };
    out.extend(256u16.to_le_bytes());
    let mut next = 0u16;
    for row in array(&catalogue["systems"])?
        .iter()
        .filter(|s| s["galaxy"] == g)
    {
        if row["system"] != next || next >= 256 {
            return Err("wrong system order".into());
        }
        out.extend(next.to_le_bytes());
        next += 1;
        if risk {
            let v = num(&row["hostileFraction"])?;
            if !(0.0..=1.0).contains(&v) {
                return Err("invalid hostile fraction".into());
            }
            out.extend(v.to_le_bytes())
        } else {
            for k in ["xLY", "yLY"] {
                out.extend(num(&row[k])?.to_le_bytes())
            }
            let name = text(&row["name"])?;
            out.push(name.len() as u8);
            out.extend(name)
        }
    }
    if next != 256 {
        return Err("missing system".into());
    }
    Ok(out)
}
fn navigation(raw: &[u8], pin: &Value) -> Result<Files> {
    let source: Value = serde_json::from_slice(raw)?;
    let mut files = Files::new();
    for (g, risk) in (0..8).map(|g| (g, false)).chain([(0, true)]) {
        let data = galaxy(&source, g, risk)?;
        let label = format!("g{:02}", g + 1);
        let file = if risk {
            "g01.route-exposure".into()
        } else {
            format!("{label}.navigation")
        };
        let mut m = json!({"sourceRevision":REV,"sourcePath":pin[0],"sourceSHA256":pin[1],"sourceBytes":raw.len(),"sourceVersion":source["version"],"output":format!("assets/legacy/{file}"),"outputSHA256":sha(&data),"outputBytes":data.len(),"systems":256});
        let manifest = if risk {
            m["format"] =
                json!("MRISK001 + LEu16 count; per row LEu16 system and LEf64 hostileFraction");
            m["notice"] = json!(NOTICE);
            m["scope"] = json!(
                "Immutable original G01 arrival exposure for read-only route scoring; no actor, encounter, market, refuel or travel authority"
            );
            "route-exposure-manifest.json".to_string()
        } else {
            m["coordinateUnit"] =
                json!("Cartesian LY; hypot(dx,dy), no anisotropic conversion/rounding");
            m["format"] = json!(
                "MNAV0001 + LEu16 count; per row LEu16 system, LEf64 xLY/yLY, u8 UTF8-name length, name bytes"
            );
            m["notice"] = json!(NOTICE);
            m["scope"] = json!(format!(
                "Original {} only; no galaxy fallback or gameplay authority from descriptive coordinates",
                label.to_uppercase()
            ));
            if g == 0 {
                "navigation-manifest.json".to_string()
            } else {
                m["galaxy"] = json!(g);
                format!("{label}-navigation-manifest.json")
            }
        };
        files.insert(file, data);
        files.insert(manifest, pretty(&m)?);
    }
    Ok(files)
}
fn unique<'a>(mut iter: impl Iterator<Item = &'a Value>) -> Result<&'a Value> {
    let first = iter.next().ok_or("missing record")?;
    if iter.next().is_some() {
        return Err("duplicate record".into());
    }
    Ok(first)
}
fn market(doc: &Value, id: u16) -> Result<&Value> {
    let m = unique(
        array(&doc["markets"])?
            .iter()
            .filter(|s| s["galaxy"] == 0 && s["system"] == id),
    )?;
    if array(&m["quotes"])?.len() != 17 {
        return Err("market must contain 17 quotes".into());
    }
    Ok(m)
}
fn markets(raw: &[u8], manifest: &Value) -> Result<Value> {
    if manifest["bytes"] != raw.len() || manifest["sha256"] != sha(raw) {
        return Err("market manifest binding changed".into());
    }
    let m: Value = serde_json::from_slice(raw)?;
    if m["version"] != VERSION || array(&m["markets"])?.len() != 2048 {
        return Err("invalid original market version or count".into());
    }
    Ok(m)
}
fn food(doc: &Value, manifest: &Value, pins: &Value) -> Result<Files> {
    let mut data = b"MMKT0001".to_vec();
    data.extend(3u16.to_le_bytes());
    let mut quotes = vec![];
    for id in SITES {
        let m = market(doc, id)?;
        let q = unique(array(&m["quotes"])?.iter().filter(|q| q["index"] == 0))?;
        if q["name"] != "Food"
            || q["unit"] != "t"
            || q["epoch"] != 0
            || q["system"] != id
            || q["worldVersion"] != VERSION
        {
            return Err("changed Food identity".into());
        }
        let ask = bounded(&q["askTenthsCR"], 1_000_000)?;
        let bid = bounded(&q["bidTenthsCR"], ask)?;
        data.extend(id.to_le_bytes());
        data.extend((ask as u32).to_le_bytes());
        data.extend((bid as u32).to_le_bytes());
        data.extend(bounded(&q["stock"], MAX_STOCK)?.to_le_bytes());
        quotes.push(q)
    }
    let mut sources = json!({});
    for k in ["manifest", "markets"] {
        sources[k] = json!({"path":pins[k][0],"sha256":pins[k][1]})
    }
    let m = json!({"sourceRevision":REV,"sources":sources,"selectedQuotes":quotes,"output":"assets/legacy/g01-food.markets","outputSHA256":sha(&data),"outputBytes":data.len(),"format":"MMKT0001 + LEu16 count; rows LEu16 system, LEu32 ask/bid credit tenths, LEu64 initial stock","sourceDescriptiveStatuses":manifest["sourceDescriptiveStatuses"],"scope":"Original initial seeds only; not live/current stock, market activation, physical admission or playable acceptance","notice":NOTICE});
    Ok(Files::from([
        ("station-services-manifest.json".into(), pretty(&m)?),
        ("g01-food.markets".into(), data),
    ]))
}
pub(crate) fn run(args: &[String]) -> Result<()> {
    if args.first().is_some_and(|s| s == "effects") {
        return effects::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "display") {
        return display::run(&args[1..]);
    }
    let [task, repo, rest @ ..] = args else {
        return Err("world navigation|food|equipment|commodities REPOSITORY [--check]".into());
    };
    if !rest.is_empty() && rest != ["--check"] {
        return Err("invalid world arguments".into());
    }
    let db = Repository::open(Path::new(repo))?;
    let pins = inputs()?;
    let files = match task.as_str() {
        "equipment" | "commodities" => commerce::read(&db, task)?,
        "navigation" => navigation(&original(&db, &pins, "worlds")?, &pins["worlds"])?,
        "food" => {
            let m = serde_json::from_slice(&original(&db, &pins, "manifest")?)?;
            food(&markets(&original(&db, &pins, "markets")?, &m)?, &m, &pins)?
        }
        _ => return Err("unknown world data".into()),
    };
    let dir = root().canonicalize()?.join("assets/legacy");
    let outputs: Vec<(PathBuf, Vec<u8>)> = files
        .into_iter()
        .map(|(name, data)| (dir.join(name), data))
        .collect();
    publish(&outputs, !rest.is_empty())
}
