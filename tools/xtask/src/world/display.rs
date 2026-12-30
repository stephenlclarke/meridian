use super::*;
use regex::Regex;
use std::fs;
#[cfg(test)]
mod tests;
const DISPLAY: &str = "crates/meridian-desktop/src/docked_screens";
const WORLDS: &str = "Sources/L337Core/Resources/OriginalWorlds/catalogue.json";
const COLUMNS: [&str; 16] = [
    "galaxy",
    "system",
    "name",
    "xLY",
    "yLY",
    "economyID",
    "economy",
    "governmentID",
    "government",
    "technology",
    "populationBillions",
    "productivityBillionCR",
    "radiusKM",
    "ringed",
    "surface",
    "climate",
];
fn display(v: &Value) -> Result<String> {
    let s = match v {
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Array(a) => a
            .iter()
            .map(display)
            .collect::<Result<Vec<_>>>()?
            .join(", "),
        Value::String(s) => s.clone(),
        Value::Bool(_) | Value::Number(_) => v.to_string(),
        _ => return Err("invalid display value".into()),
    };
    if s.contains(['\r', '\t', '\n']) {
        return Err("TSV separator".into());
    }
    Ok(s)
}
fn row<'a>(out: &mut String, cols: impl IntoIterator<Item = &'a Value>) -> Result<()> {
    for (i, v) in cols.into_iter().enumerate() {
        if i > 0 {
            out.push('\t')
        }
        out.push_str(&display(v)?);
    }
    out.push('\n');
    Ok(())
}
fn systems(raw: &[u8]) -> Result<String> {
    let doc: Value = serde_json::from_slice(raw)?;
    let rows = array(&doc["systems"])?;
    if rows.len() != 2048 {
        return Err("wrong world count".into());
    }
    let mut data = String::new();
    for item in rows {
        row(&mut data, COLUMNS.map(|k| &item[k]))?
    }
    Ok(data)
}
fn record(path: &str, b: &[u8]) -> Value {
    json!({"path":path,"bytes":b.len(),"sha256":sha(b)})
}
fn build(mut blob: impl FnMut(&str) -> Result<Vec<u8>>) -> Result<Files> {
    let mut sources = vec![];
    let mut read = |path: &str| -> Result<Vec<u8>> {
        let raw = blob(path)?;
        sources.push(record(path, &raw));
        Ok(raw)
    };
    let worlds = systems(&read(WORLDS)?)?;
    let mut objects = String::new();
    let mut specs = String::new();
    let mut kinds = json!({});
    for id in 1..=171 {
        let d = crate::fleet::model(&read(&format!(
            "docs/fleet-design-v2/ships/SH{id:03}.toml"
        ))?)?;
        let k = string(&d["objectKind"])?;
        kinds[k] = json!(kinds[k].as_u64().unwrap_or_default() + 1);
        row(
            &mut objects,
            [
                &d["id"],
                &d["name"],
                &d["family"],
                &d["objectKind"],
                &d["classification"],
                &d["access"]["playerFlyable"],
                &d["access"]["purchasePolicy"],
                &d["decisionStatus"],
            ],
        )?;
        for group in [
            "performance",
            "accommodation",
            "fitting",
            "geometry",
            "medusaConfigurations",
        ] {
            if let Some(fields) = d.get(group) {
                for (key, v) in fields.as_object().ok_or("missing fields")? {
                    if !v.is_object() {
                        row(&mut specs, [&d["id"], &json!(group), &json!(key), v])?
                    }
                }
            }
        }
    }
    if kinds != json!({"ship":162,"station":6,"capsule":1,"platform":1,"other":1}) {
        return Err("object kinds changed".into());
    }
    kinds
        .as_object_mut()
        .ok_or("expected counts")?
        .shift_remove("ship");
    for key in "ScreenNavigation StationScreenGuide DockedChartDisplay GalaxyBrowsing SystemDisplay ShipShowroom ShowroomDisplay ShowroomGeometry EquipmentDisplay EquipmentGroups EquipmentRuntimeCatalog EquipmentModuleReadout EquipmentModuleTemplates MarketDisplayOrder MarketInteraction StationDisplay ChartDisplay CompactScreens GameTypography Display CockpitDisplay OriginalFleetR3Data OriginalFleetDefinition".split_whitespace(){
 read(&format!("Sources/L337Core/{key}.swift"))?;
 }
    read("Sources/L337Mac/L337App.swift")?;
    let mut out = Files::from([("ORIGINAL-L337-MIT.txt".into(), read("LICENSE")?)]);
    let mut outputs = vec![];
    for (path, s) in [
        ("data/worlds.tsv", worlds),
        ("data/objects.tsv", objects),
        ("data/specifications.tsv", specs),
    ] {
        outputs.push(record(path, s.as_bytes()));
        out.insert(path.into(), s.into_bytes());
    }
    let m = json!({"revision":REV,"tree":"68fec574df12ddf74acb14747e0dd6839f478642","scope":"Exact display facts and screen behavior references. No meshes/textures/Elite/Oolite assets imported; no acquisition, runtime readiness or legal clearance inferred from authored catalogue.","objects":171,"ships":162,"otherObjectKinds":kinds,"normalWorlds":2048,"hiddenPlughWorldsImported":false,"sources":sources,"outputs":outputs});
    out.insert("SOURCE.json".into(), pretty(&m)?);
    Ok(out)
}
fn validate(files: &Files, dir: &Path) -> Result<Value> {
    let m: Value = serde_json::from_slice(&files["SOURCE.json"])?;
    if m["revision"] != REV
        || array(&m["sources"])?.len() != 197
        || array(&m["outputs"])?.len() != 3
    {
        return Err("wrong revision or inventory".into());
    }
    for pin in array(&m["outputs"])? {
        let k = string(&pin["path"])?;
        if record(k, files.get(k).ok_or("missing asset")?) != *pin {
            return Err("changed asset".into());
        }
    }
    let rows = |key: &str| -> Result<Vec<Vec<&str>>> {
        let s = std::str::from_utf8(&files[key])?;
        if !s.ends_with('\n') || s.contains('\r') {
            return Err("expected LF".into());
        }
        Ok(s.lines().map(|line| line.split('\t').collect()).collect())
    };
    let worlds = rows("data/worlds.tsv")?;
    let mut negative = false;
    for (i, w) in worlds.iter().enumerate() {
        if w.len() != 16 || w[0].parse::<usize>()? != i / 256 || w[1].parse::<usize>()? != i % 256 {
            return Err("invalid world order".into());
        }
        for j in [3, 4, 10, 11] {
            let n = w[j].parse::<f64>()?;
            if !n.is_finite() {
                return Err("nonfinite coordinates".into());
            }
            negative |= j <= 4 && n < 0.;
        }
    }
    let objects = rows("data/objects.tsv")?;
    let specs = rows("data/specifications.tsv")?;
    if worlds.len() != 2048
        || objects.len() != 171
        || objects
            .iter()
            .enumerate()
            .any(|(i, o)| o.len() != 8 || o[0] != format!("SH{:03}", i + 1))
        || objects.iter().filter(|o| o[3] == "ship").count() != 162
        || specs
            .iter()
            .any(|s| s.len() != 4 || !objects.iter().any(|o| o[0] == s[0]))
    {
        return Err("invalid catalogue".into());
    }
    let text = fs::read_to_string(dir.join("tests.rs"))?;
    let tests: Vec<_> = Regex::new(r"#\[test\]\s*fn\s+(\w+)")?
        .captures_iter(&text)
        .map(|m| m[1].to_owned())
        .collect();
    let record: Value = serde_json::from_slice(&fs::read(dir.join("INTEGRATION.json"))?)?;
    if tests.is_empty() || record["authoredTests"] != json!(tests) {
        return Err("unexpected test inventory".into());
    }
    for link in
        Regex::new(r"\]\(([^)]+)\)")?.captures_iter(&fs::read_to_string(dir.join("README.md"))?)
    {
        if !link[1].contains("://") && !dir.join(&link[1]).is_file() {
            return Err(format!("broken link {}", &link[1]).into());
        }
    }
    Ok(
        json!({"status":"SOURCE_ONLY_PASS;DOES_NOT_EXECUTE_RUST_TESTS","immutableSourceFiles":197,"worlds":2048,"ships":162,"otherObjects":9,"objects":171,"specificationFields":specs.len(),"authoredRustTests":tests.len(),"negativeOriginalCoordinatesPreserved":negative}),
    )
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let [repo, rest @ ..] = args else {
        return Err("world display REPOSITORY [--check]".into());
    };
    if !rest.is_empty() && rest != ["--check"] {
        return Err("unexpected flags".into());
    }
    let db = Repository::open(Path::new(repo))?;
    let dir = root().canonicalize()?.join(DISPLAY);
    let files = build(|p| Ok(db.blob(REV, p)?))?;
    let report = validate(&files, &dir)?;
    let paths = files
        .into_iter()
        .map(|(k, v)| (dir.join(k), v))
        .collect::<Vec<_>>();
    publish(&paths, !rest.is_empty())?;
    println!("{report}");
    Ok(())
}
