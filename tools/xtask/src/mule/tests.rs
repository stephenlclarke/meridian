use super::*;
use registry::{ENTRY, Entry, Plan};
use std::sync::LazyLock;
mod entries;
mod importer;

static PLAN: LazyLock<Plan> =
    LazyLock::new(|| Plan::load(&root()).unwrap_or_else(|e| panic!("{e}")));
fn entry(plan: &Plan, name: &str) -> usize {
    plan.entries
        .iter()
        .position(|e| e.name == name)
        .unwrap_or_else(|| panic!("missing {name}"))
}
fn source(name: &str) -> Result<String> {
    Ok(fs::read_to_string(root().join(CORE).join(name))?)
}
fn drift(name: &str) -> Result<()> {
    let mut data = source(name)?;
    data.push('\n');
    assert!(PLAN.restore(name, &data).is_err(), "{name}");
    Ok(())
}
fn write(dir: &Path, path: &str, bytes: impl AsRef<[u8]>) -> Result<PathBuf> {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().ok_or("parent")?)?;
    fs::write(&path, bytes)?;
    Ok(path)
}
#[test]
fn bundled_assets_core_inverse_and_reference_bindings_agree() -> Result<()> {
    assert_eq!(
        verify(&root())?,
        serde_json::from_str::<Value>(include_str!("tests/expected.json"))?
    );
    Ok(())
}
#[test]
fn each_protected_file_restores_to_its_immutable_blob() -> Result<()> {
    assert_eq!(PLAN.pins.len(), 115);
    for (name, pin) in &PLAN.pins {
        assert_eq!(&sha(PLAN.restore(name, &source(name)?)?.as_bytes()), pin);
    }
    Ok(())
}
#[test]
fn unrelated_edit_in_nested_protected_source_refuses() -> Result<()> {
    drift("flight/emp/tests.rs")
}
#[test]
fn unrelated_edit_outside_new_inverse_refuses() -> Result<()> {
    let files = &PLAN.entries[entry(&PLAN, "equipment-flight-computer")].files;
    drift(
        PLAN.pins
            .keys()
            .find(|k| !files.contains_key(*k))
            .ok_or("missing control")?,
    )
}
fn pinned(owner: &str, count: usize) -> Result<()> {
    let e = &PLAN.entries[entry(&PLAN, owner)];
    assert_eq!(e.files.len(), count);
    for name in e.files.keys() {
        drift(name)?;
    }
    let tmp = tempfile::tempdir()?;
    let mut spec = json(&root(), &format!("integration/{owner}/{ENTRY}"))?;
    let path = string(&spec["manifest"])?;
    let mut raw = read(&root(), path)?;
    raw.push(b'\n');
    let file = write(tmp.path(), path, &raw)?;
    let parse = |v: &Value| {
        Entry::parse(
            tmp.path(),
            &PLAN.pins,
            owner,
            v.to_string().as_bytes(),
            true,
        )
    };
    assert!(parse(&spec).is_err());
    if owner == "scanner-preview" {
        assert_eq!(spec["base"], "344b2bf1b46bcf7c2ab62094e7200f8abc7da9c3");
        let mut forged: Value = serde_json::from_slice(&raw)?;
        forged["base"] = json!("98ebd952a2b76f2c9dba424ff77037381cffb7a0");
        let bytes = serde_json::to_vec(&forged)?;
        fs::write(file, &bytes)?;
        spec["sha256"] = json!(sha(&bytes));
        assert!(parse(&spec).is_err());
    }
    Ok(())
}
macro_rules! check_pin {
    ($test:ident,$owner:literal,$n:literal) => {
        #[test]
        fn $test() -> Result<()> {
            pinned(concat!("equipment-", $owner), $n)
        }
    };
}
check_pin!(
    altered_inverse_cannot_authorize_an_unrelated_edit,
    "flight-computer",
    17
);
check_pin!(
    hyperspace_inverse_is_pinned_and_each_changed_source_remains_exact,
    "hyperspace-drive",
    12
);
check_pin!(
    stock_shield_inverse_is_pinned_and_each_changed_source_remains_exact,
    "stock-shield",
    16
);
check_pin!(
    fuel_storage_inverse_is_pinned_and_each_changed_source_remains_exact,
    "fuel-storage",
    22
);
check_pin!(
    solar_scoops_inverse_is_pinned_and_each_changed_source_remains_exact,
    "solar-scoops",
    16
);
check_pin!(
    stock_ecm_inverse_is_pinned_and_every_changed_source_remains_exact,
    "stock-ecm",
    16
);
check_pin!(
    stock_ecm_field_inverse_is_pinned_and_every_changed_source_remains_exact,
    "stock-ecm-field",
    12
);

#[test]
fn component_triangle_may_not_use_a_neighbouring_part_vertex() -> Result<()> {
    geometry::triangles(&[json!([5, 6, 7])], 5..8, 0, &mut vec![])?;
    assert!(geometry::triangles(&[json!([5, 6, 8])], 5..8, 0, &mut vec![]).is_err());
    Ok(())
}
const STAG: &str = "pub mod stag_liner;\n\n";
#[test]
fn hull_publications_must_each_be_removed_exactly_once() -> Result<()> {
    let data = source("lib.rs")?;
    let declarations = PLAN
        .entries
        .iter()
        .filter_map(|e| e.declaration.as_ref().map(|d| d.line.as_str()));
    for line in declarations.chain([STAG]) {
        assert_eq!(data.matches(line).count(), 1);
        let removed = data.replace(line, "");
        assert!(PLAN.restore("lib.rs", &removed).is_err());
        assert!(PLAN.restore("lib.rs", &format!("{data}{line}")).is_err());
        if line != STAG {
            assert!(PLAN.restore("lib.rs", &format!("{removed}{line}")).is_err());
        }
    }
    Ok(())
}
fn intermediate(plan: &Plan, stop: usize, name: &str) -> Result<String> {
    let mut text = source(name)?;
    for e in &plan.entries[..stop] {
        e.undo(name, &mut text)?;
    }
    Ok(text)
}
#[test]
fn scanner_preview_inverse_restores_the_main_hull_publications_first() -> Result<()> {
    let [scanner, rabbit, vulture, arna] = [
        "scanner-preview",
        "sh066-rabbit-explorer",
        "sh065-vulture-raider",
        "sh064-arna-cutter",
    ]
    .map(|name| entry(&PLAN, name));
    assert!(scanner < rabbit && rabbit < vulture && vulture < arna);
    let main = intermediate(&PLAN, rabbit, "lib.rs")?;
    for i in [rabbit, vulture, arna] {
        let line = &PLAN.entries[i]
            .declaration
            .as_ref()
            .ok_or("missing declaration")?
            .line;
        assert_eq!(main.matches(line).count(), 1);
    }
    assert_eq!(
        sha(main.as_bytes()),
        PLAN.entries[scanner].files["lib.rs"].before
    );
    Ok(())
}
#[test]
fn scanner_preview_inverse_rejects_source_drift_wrong_parent_and_forged_preimage() -> Result<()> {
    pinned("scanner-preview", 40)?;
    let mut plan = Plan::load(&root())?;
    let i = entry(&plan, "scanner-preview");
    let name = plan.entries[i]
        .files
        .keys()
        .next()
        .ok_or("empty scanner")?
        .clone();
    let current = intermediate(&plan, i, &name)?;
    let old = intermediate(&plan, i + 1, &name)?;
    plan.entries[i]
        .files
        .insert(name.clone(), inverse::diff(&(old + "\n"), &current)?);
    assert!(plan.restore(&name, &source(&name)?).is_err());
    Ok(())
}
#[test]
fn historical_scanner_preview_receipts_are_preserved_separately_from_main() -> Result<()> {
    let raw = read(
        &root(),
        "integration/scanner-preview/HISTORICAL-PREVIEW.json",
    )?;
    assert_eq!(
        sha(&raw),
        "70fb923e8c797f8df3882951605e812312dceec8bfab796e200f9f20b7fee6b8"
    );
    let binding: Value = serde_json::from_slice(&raw)?;
    assert_eq!(binding["protectedFiles"], 115);
    let receipts = binding["receipts"].as_object().ok_or("missing receipts")?;
    assert_eq!(receipts.len(), 8);
    for (name, pin) in receipts {
        assert_eq!(sha(&read(&root(), name)?), *pin);
    }
    let scanner = json(
        &root(),
        "integration/sh001-mule/SCANNER-TARGET-CYCLE-INVERSE.json",
    )?;
    assert_eq!(scanner["base"], "98ebd952a2b76f2c9dba424ff77037381cffb7a0");
    assert_eq!(
        scanner["files"].as_object().ok_or("missing files")?.len(),
        6
    );
    Ok(())
}
#[test]
fn historical_stag_check_still_refuses_a_forged_preimage() -> Result<()> {
    let mut plan = Plan::load(&root())?;
    let i = entry(&plan, "equipment-flight-computer");
    let old = intermediate(&plan, i + 1, "lib.rs")?;
    let current = intermediate(&plan, i, "lib.rs")?;
    assert_eq!(old.matches(STAG).count(), 1);
    for forged in [old.replace(STAG, ""), old + STAG] {
        plan.entries[i]
            .files
            .insert("lib.rs".into(), inverse::diff(&forged, &current)?);
        assert!(plan.restore("lib.rs", &source("lib.rs")?).is_err());
    }
    Ok(())
}
#[test]
fn exact_offsets_restore_multiple_changed_spans() -> Result<()> {
    let old = "old\nkeep\ndelete\nkeep2\nold final";
    let new = "new\nkeep\nkeep2\ninsert\nnew final";
    let r = inverse::diff(old, new)?;
    assert!(r.hunks.len() > 1);
    assert_eq!(r.restore(new)?, old);
    for altered in [new.to_owned() + "\n", new.replace("keep2", "changed")] {
        assert!(r.restore(&altered).is_err());
    }
    let mut other = new.to_string();
    PLAN.entries[entry(&PLAN, "scanner-preview")].undo("unrelated", &mut other)?;
    assert_eq!(other, new);
    let unicode = inverse::diff("🦀\r\nold\r", "🦀\r\nnew\r")?;
    assert_eq!(unicode.hunks[0].offset, 6);
    Ok(())
}
#[test]
fn wrong_offsets_and_original_hash_refuse() -> Result<()> {
    let text = "keep\nnew\n";
    let mut record = inverse::diff("keep\nold\n", text)?;
    record.hunks[0].offset = 0;
    assert!(record.restore(text).is_err());
    record.hunks[0].offset = 5;
    record.before = sha(b"unrelated");
    assert!(record.restore(text).is_err());
    Ok(())
}
#[test]
fn generator_only_records_changed_protected_paths() -> Result<()> {
    let t = tempfile::tempdir()?;
    let dir = t.path().join(CORE);
    write(&dir, "a.rs", "unchanged\n")?;
    write(&dir, "b.rs", "now\n")?;
    write(&dir, "outside.rs", "ignored\n")?;
    let base = inverse::DEFAULT_BASE;
    let mut specs = Vec::new();
    let files = ["a.rs".to_owned(), "b.rs".to_owned()];
    let result = inverse::generate_files(t.path(), base, files.iter(), |s| {
        specs.push(s.to_owned());
        Ok(if s.ends_with("a.rs") {
            "unchanged\n"
        } else {
            "old\n"
        }
        .into())
    })?;
    assert_eq!(specs, files.map(|f| format!("{base}:{CORE}/{f}")));
    assert_eq!(result.base, base);
    assert_eq!(result.files.len(), 1);
    assert_eq!(result.files["b.rs"].restore("now\n")?, "old\n");
    Ok(())
}
#[test]
fn generator_rejects_noncanonical_base_before_git_or_reading_pins() {
    for base in [
        String::new(),
        "a".repeat(39),
        "a".repeat(41),
        "A".repeat(40),
        "g".repeat(40),
        format!("-{}", "a".repeat(39)),
        "a".repeat(39) + "\n",
    ] {
        assert!(
            inverse::generate(Path::new("nonexistent"), &base)
                .is_err_and(|e| e.to_string().contains("commit SHA"))
        );
    }
}
