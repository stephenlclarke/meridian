//! Imports join the original authored data to independent Swift runtime witnesses.
use super::*;
use crate::fleet::model;
use regex::Regex;
mod commodities;
mod equipment;
#[cfg(test)]
mod tests;

const TREE: &str = "68fec574df12ddf74acb14747e0dd6839f478642";
fn spec() -> Result<Value> {
    Ok(serde_json::from_str(include_str!("commerce.json"))?)
}
fn fields(v: &Value) -> Result<&serde_json::Map<String, Value>> {
    v.as_object().ok_or_else(|| "object required".into())
}
fn source<'a>(raw: &'a Files, key: &str) -> Result<&'a str> {
    Ok(std::str::from_utf8(raw.get(key).ok_or("source missing")?)?)
}
pub(super) fn read(db: &Repository, name: &str) -> Result<Files> {
    let pins = spec()?;
    let raw = fields(&pins[name])?
        .keys()
        .map(|key| Ok((key.clone(), original(db, &pins[name], key)?)))
        .collect::<Result<Files>>()?;
    convert(&pins, name, &raw)
}
fn convert(spec: &Value, name: &str, raw: &Files) -> Result<Files> {
    let pins = fields(&spec[name])?;
    if raw.len() != pins.len() {
        return Err("incomplete commerce sources".into());
    }
    let mut manifest = json!({"sourceRevision":REV,"sourceTree":TREE,"sources":{}});
    for (key, pin) in pins {
        let b = raw.get(key).ok_or("missing pinned input")?;
        if sha(b) != pin[1] {
            return Err(format!("changed source {key}").into());
        }
        manifest["sources"][key] = json!({"path":pin[0],"sha256":pin[1],"bytes":b.len()});
    }
    let (file, mut outputs) = match name {
        "commodities" => (
            "commodity-content-manifest.json",
            commodities::encode(raw, spec, &mut manifest)?,
        ),
        "equipment" => (
            "equipment-content-manifest.json",
            equipment::encode(raw, spec, &mut manifest)?,
        ),
        _ => return Err("unsupported commerce import".into()),
    };
    manifest["notice"] = json!(NOTICE);
    manifest["scope"] = spec[format!("{name}Spec")]["scope"].clone();
    outputs.insert(file.into(), pretty(&manifest)?);
    Ok(outputs)
}
