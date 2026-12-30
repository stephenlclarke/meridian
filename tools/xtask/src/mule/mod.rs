//! SH001 source binding, geometry replay and protected gameplay history.
use crate::{Result, Value, array, fleet::sha, index, num, root, string};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};
const CORE: &str = "crates/meridian-core/src";
const ASSET: &str = "assets/fleet/sh001";
macro_rules! ensure {
 ($predicate:expr,$($msg:tt)*)=>{if !$predicate{return Err(format!($($msg)*).into());}};
}
mod geometry;
mod import;
mod inverse;
mod registry;
#[cfg(test)]
mod tests;
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

// Serde rejects duplicate struct fields. Apply the same rule to dynamic keys.
fn unique<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    d: D,
) -> std::result::Result<BTreeMap<String, T>, D::Error> {
    struct Map<T>(std::marker::PhantomData<T>);
    impl<'de, T: serde::Deserialize<'de>> serde::de::Visitor<'de> for Map<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique object keys")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut result = BTreeMap::new();
            while let Some((k, v)) = map.next_entry::<String, T>()? {
                if result.insert(k.clone(), v).is_some() {
                    return Err(serde::de::Error::custom(format!("duplicate JSON key: {k}")));
                }
            }
            Ok(result)
        }
    }
    d.deserialize_map(Map(std::marker::PhantomData))
}

fn checked(root: &Path, path: &Path, dir: bool) -> Result<PathBuf> {
    let mut current = root.to_owned();
    let relative = if path.is_absolute() {
        path.strip_prefix(root)?
    } else {
        path
    };
    for part in relative.components() {
        let Component::Normal(part) = part else {
            return Err("noncanonical relative path".into());
        };
        current.push(part);
        let meta = fs::symlink_metadata(&current)?;
        ensure!(
            !meta.is_symlink(),
            "symlink in protected binding: {}",
            current.display()
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(meta.file_attributes() & 0x400 == 0, "redirected path");
        }
    }
    ensure!(
        if dir {
            current.is_dir()
        } else {
            current.is_file()
        },
        "wrong path type: {}",
        current.display()
    );
    Ok(current)
}
fn read(root: &Path, path: &str) -> Result<Vec<u8>> {
    ensure!(
        !path.contains('\\')
            && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
            && !Path::new(path).is_absolute(),
        "invalid asset path {path}"
    );
    Ok(fs::read(checked(root, Path::new(path), false)?)?)
}
fn json(root: &Path, path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&read(root, path)?)?)
}
fn pretty(value: &impl serde::Serialize) -> Result<Vec<u8>> {
    use std::fmt::Write;
    let mut text = String::new();
    for c in serde_json::to_string_pretty(value)?.encode_utf16() {
        if c < 127 {
            text.push(c as u8 as char);
        } else {
            write!(text, "\\u{c:04x}")?;
        }
    }
    text.push('\n');
    Ok(text.into_bytes())
}
fn bound(root: &Path, pin: &Value) -> Result<Vec<u8>> {
    let bytes = read(root, string(&pin["path"])?)?;
    ensure!(
        bytes.len() == index(&pin["bytes"])? && sha(&bytes) == pin["sha256"],
        "binding mismatch {pin}"
    );
    Ok(bytes)
}
fn verify(root: &Path) -> Result<Value> {
    let groups = geometry::verify(root)?;
    let plan = registry::Plan::load(root)?;
    let mut unchanged = 0;
    for name in plan.pins.keys() {
        let source = fs::read_to_string(root.join(CORE).join(name))?;
        unchanged += usize::from(plan.restore(name, &source)? == source);
    }
    let mut report = json!({"status":"PASS_SOURCE_ONLY","protectedGameplayCoreFilesUnchanged":unchanged,
 "protectedCoreFilesWithCommanderLaunch":2,"protectedCoreFilesWithMuleHooks":6});
    for (owner, field) in [
        ("flight-computer", "FlightComputer"),
        ("hyperspace-drive", "HyperspaceDrive"),
        ("stock-shield", "StockShield"),
        ("fuel-storage", "FuelStorage"),
        ("solar-scoops", "SolarScoops"),
        ("stock-ecm", "StockEcm"),
        ("stock-ecm-field", "StockEcmField"),
    ] {
        let name = format!("equipment-{owner}");
        let entry = plan
            .entries
            .iter()
            .find(|e| e.name == name)
            .ok_or_else(|| format!("missing {name}"))?;
        report[format!("protectedCoreFilesWith{field}Changes")] = entry.files.len().into();
    }
    report["protectedCoreFilesChecked"] = plan.pins.len().into();
    bindings(root, &groups, &mut report)?;
    report["vertexEncoding"] = 5344.into();
    report["triangleEncoding"] = 9008.into();
    report["constructorsOrContactOrContainmentOrCompilerExecuted"] = false.into();
    Ok(report)
}
fn bindings(root: &Path, groups: &Value, report: &mut Value) -> Result<()> {
    use regex::Regex;
    let dir = root.join("integration/sh001-mule");
    let binding = json(&dir, "CURRENT-GAMEPLAY.json")?;
    let patch = read(&dir, "CURRENT-GAMEPLAY.patch")?;
    ensure!(
        sha(&patch) == binding["moduleDeclarationPatchSHA256"],
        "historical patch"
    );
    let added: Vec<_> = std::str::from_utf8(&patch)?
        .lines()
        .filter(|s| s.starts_with('+') && !s.starts_with("+++"))
        .collect();
    ensure!(
        added == ["+pub mod mule;", "+mod mule;"],
        "module publications"
    );
    let core = root.join(CORE);
    let speed = fs::read_to_string(core.join("mule.rs"))?;
    let speed = Regex::new(r"const MULE_MAX_SPEED_UNITS: f32 = ([0-9.]+);")?
        .captures(&speed)
        .ok_or("missing speed")?[1]
        .parse::<f64>()?;
    let contract: Value =
        toml::from_str(&fs::read_to_string(root.join(ASSET).join("contract.toml"))?)?;
    ensure!(
        num(&contract["performance"]["maxSpeed"])? == speed,
        "speed mismatch"
    );
    let text = fs::read_to_string(core.join("mule/tightness_tests.rs"))?;
    let rims = text
        .split_once("const WELL_RIMS:")
        .ok_or("missing rims")?
        .1
        .split_once("];")
        .ok_or("rim bounds")?
        .0;
    let mut pairs = Regex::new(r"\((\d+), (\d+)\)")?
        .captures_iter(rims)
        .map(|c| format!("{},{}", &c[1], &c[2]))
        .collect::<Vec<_>>()
        .into_iter();
    ensure!(pairs.len() == 84, "rim count");
    for part in array(&groups["design"])? {
        let name = string(&part["name"])?;
        if name.contains("/service-well-") && !name.contains("/recess-") {
            ensure!(
                pairs.next() == Some(format!("{},{}", part["piece"], part["vertexStart"])),
                "rim mismatch"
            );
        }
    }
    ensure!(pairs.next().is_none(), "extra rim");
    let world = json(&dir, "WORLD-BINDING.json")?;
    bound(root, &world["canonicalPatch"])?;
    ensure!(
        world["currentRootCoreFiles"]
            .as_object()
            .map_or(0, |o| o.len())
            == 135
            && world["modifiedCurrentFiles"]
                .as_object()
                .map_or(0, |o| o.len())
                == 3,
        "World inventory"
    );
    let criteria = json(&dir, "CRITERIA.json")?;
    ensure!(
        bound(root, &criteria["prePrRenasRestoreFixture"])?.starts_with(b"MERSAVE1\x11\x00"),
        "Renas fixture"
    );
    let re = Regex::new(r"#\[test\]\s*fn\s+(\w+)\(")?;
    let mut total = 0;
    for (key, module, count) in [
        ("newCoreTests", "mule/tests.rs", 11),
        ("worldCoreTests", "flight/mule_validation/tests.rs", 6),
        ("tightnessCoreTests", "mule/tightness_tests.rs", 5),
        ("geometryCoreTests", "mule/geometry.rs", 1),
        ("restoreCoreTests", "flight/mule_renas/tests.rs", 1),
    ] {
        let path = format!("{CORE}/{module}");
        let text = fs::read_to_string(root.join(&path))?;
        let entries = array(&criteria[key])?;
        ensure!(
            entries.len() == count
                && re.captures_iter(&text).map(|c| c[1].to_owned()).eq(entries
                    .iter()
                    .map(|e| e["name"].as_str().unwrap_or("").to_owned()))
                && entries
                    .iter()
                    .all(|e| e["file"] == path && e["status"] == "UNRUN"),
            "test inventory {key}"
        );
        report[key] = count.into();
        total += count;
    }
    ensure!(criteria["totalMuleCoreTests"] == total, "Mule test count");
    report["totalMuleCoreTests"] = total.into();
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    use std::io::Write;
    let root = root();
    match args.split_first().map(|(a, b)| (a.as_str(), b)) {
        Some(("inverse", rest)) if rest.len() <= 1 => {
            let base = rest.first().map_or(inverse::DEFAULT_BASE, String::as_str);
            return Ok(std::io::stdout().write_all(&pretty(&inverse::generate(&root, base)?)?)?);
        }
        Some(("verify", [])) => println!(
            "{}",
            serde_json::to_string(&verify(&root)?)?
                .replace(',', ", ")
                .replace(':', ": ")
        ),
        Some(("import", rest)) => return import::run(&root, rest),
        _ => return Err("expected mule verify | inverse [commit] | import --help".into()),
    }
    Ok(())
}
