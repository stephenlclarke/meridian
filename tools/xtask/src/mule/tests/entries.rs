use super::*;
use registry::{FROZEN, Pins, discover, order};

fn declaration(name: &str, before: &str, after: &str) -> Value {
    json!({"schema":1,"kind":"declaration","id":name,"module":name,"before":before,"after":after,"undoBefore":[],"undoAfter":[]})
}
fn parse(v: Value) -> Result<Entry> {
    Entry::parse(
        Path::new("."),
        &Pins::new(),
        string(&v["id"])?,
        v.to_string().as_bytes(),
        true,
    )
}
fn spec(name: &str) -> String {
    format!("integration/{name}/{ENTRY}")
}
fn setup() -> Result<tempfile::TempDir> {
    let t = tempfile::tempdir()?;
    write(
        t.path(),
        &spec("one"),
        declaration("one", "a\n", "b\n").to_string(),
    )?;
    write(
        t.path(),
        FROZEN,
        json!({"schema":1,"entries":{}}).to_string(),
    )?;
    Ok(t)
}
fn load(root: &Path) -> Result<Vec<Entry>> {
    discover(root, &Pins::new(), &sha(&read(root, FROZEN)?))
}
#[test]
fn frozen_inventory_requires_original_owner_and_bytes() -> Result<()> {
    let tmp = setup()?;
    let dir = tmp.path();
    let raw = read(dir, &spec("one"))?;
    let index = write(
        dir,
        FROZEN,
        json!({"schema":1,"entries":{"one":sha(&raw)}}).to_string(),
    )?;
    assert_eq!(load(dir)?[0].name, "one");
    fs::remove_file(dir.join(spec("one")))?;
    assert!(load(dir).is_err());
    let other = write(dir, &spec("other"), &raw)?;
    assert!(load(dir).is_err());
    fs::remove_file(other)?;
    write(dir, &spec("one"), [raw.as_slice(), b"\n"].concat())?;
    assert!(load(dir).is_err());
    fs::write(index, b"{}")?;
    assert!(discover(dir, &Pins::new(), registry::FROZEN_SHA).is_err());
    Ok(())
}
#[test]
fn duplicate_declaration_and_json_keys_refuse() -> Result<()> {
    let tmp = setup()?;
    let dir = tmp.path();
    write(dir, &format!("{CORE}/one.rs"), "")?;
    let mut record = declaration("two", "a\n", "b\n");
    record["module"] = json!("one");
    let path = write(dir, &spec("two"), record.to_string())?;
    assert!(load(dir).is_err_and(|e| e.to_string().contains("duplicate protected declaration")));
    fs::write(path, record.to_string().replacen('{', r#"{"id":"two","#, 1))?;
    assert!(load(dir).is_err_and(|e| e.to_string().contains("duplicate field")));
    assert!(serde_json::from_str::<inverse::Inverse>(r#"{"base":"a","files":{"f":{"beforeSHA256":"","afterSHA256":"","hunks":[]},"f":{"beforeSHA256":"","afterSHA256":"","hunks":[]}}}"#).is_err());
    Ok(())
}
#[test]
fn missing_current_module_refuses() -> Result<()> {
    let tmp = setup()?;
    let dir = tmp.path();
    assert!(load(dir).is_err());
    write(dir, &format!("{CORE}/one.rs"), "")?;
    load(dir)?;
    write(dir, &format!("{CORE}/one/mod.rs"), "")?;
    assert!(load(dir).is_err());
    Ok(())
}
#[cfg(unix)]
#[test]
fn linked_entry_refuses() -> Result<()> {
    let tmp = setup()?;
    let dir = tmp.path();
    let path = dir.join(spec("one"));
    let real = dir.join("real");
    fs::rename(&path, &real)?;
    std::os::unix::fs::symlink(real, path)?;
    assert!(load(dir).is_err_and(|e| e.to_string().contains("symlink")));
    Ok(())
}
fn blob(name: &str, path: &str, old: &str, new: &str) -> Result<Entry> {
    let mut e = parse(declaration(name, "a\n", "b\n"))?;
    e.declaration = None;
    e.files.insert(path.into(), inverse::diff(old, new)?);
    Ok(e)
}
#[test]
fn new_inverse_is_owner_bound_and_byte_pinned() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let path = "integration/flight-upgrade/PROTECTED-CORE-INVERSE.json";
    let base = "1".repeat(40);
    let raw = serde_json::to_vec(
        &json!({"base":base,"files":{"flight.rs":inverse::diff("old","new")?}}),
    )?;
    let file = write(dir, path, &raw)?;
    let mut spec = json!({"id":"flight-upgrade","schema":1,"kind":"inverse","label":"flight upgrade","base":base,"manifest":path,"sha256":sha(&raw),"undoBefore":[],"undoAfter":[]});
    let pins = Pins::from([("flight.rs".into(), sha(b"old"))]);
    let parse = |v: &Value| {
        Entry::parse(
            dir,
            &pins,
            "flight-upgrade",
            v.to_string().as_bytes(),
            false,
        )
    };
    let entry = parse(&spec)?;
    let mut s = "new".into();
    entry.undo("flight.rs", &mut s)?;
    assert_eq!(s, "old");
    assert!(entry.undo("flight.rs", &mut s).is_err());
    fs::write(&file, b"changed")?;
    assert!(parse(&spec).is_err());
    fs::write(file, &raw)?;
    spec["base"] = json!("2".repeat(40));
    assert!(parse(&spec).is_err());
    spec["base"] = json!(base);
    for bad in [
        "integration/another/PROTECTED-CORE-INVERSE.json",
        "../escape",
        "/tmp/escape",
    ] {
        spec["manifest"] = json!(bad);
        assert!(parse(&spec).is_err());
    }
    Ok(())
}
#[test]
fn fails_for_missing_duplicate_self_opposing_or_cyclic_dependencies() -> Result<()> {
    for (before, after) in [
        (json!(["two", "two"]), json!([])),
        (json!(["first"]), json!([])),
        (json!(["two"]), json!(["two"])),
    ] {
        let mut rec = declaration("first", "a\n", "b\n");
        rec["undoBefore"] = before;
        rec["undoAfter"] = after;
        assert!(parse(rec).is_err());
    }
    let mut a = declaration("first", "a\n", "b\n");
    a["undoBefore"] = json!(["second"]);
    let mut b = declaration("second", "c\n", "d\n");
    b["undoBefore"] = json!(["first"]);
    assert!(order(vec![parse(a.clone())?]).is_err());
    assert!(order(vec![parse(a)?, parse(b)?]).is_err());
    Ok(())
}
#[test]
fn independent_declarations_can_share_an_outer_anchor() -> Result<()> {
    for reverse in [true, false] {
        let mut entries = vec![
            parse(declaration("left", "a\n", "b\n"))?,
            parse(declaration("right", "b\n", "c\n"))?,
        ];
        if reverse {
            entries.reverse();
        }
        let mut data = "a\npub mod left;\nb\npub mod right;\nc\n".into();
        for e in &entries {
            e.undo("lib.rs", &mut data)?;
        }
        assert_eq!(data, "a\nb\nc\n");
        assert_eq!(order(entries)?[0].name, "left");
    }
    Ok(())
}
#[test]
fn same_gap_and_consumed_context_need_explicit_order() -> Result<()> {
    let rabbit = || parse(declaration("rabbit", "a\n", "b\n"));
    let mut rhino = declaration("rhino", "pub mod rabbit;\n", "b\n");
    assert!(order(vec![rabbit()?, parse(rhino.clone())?]).is_err());
    assert!(
        order(vec![
            rabbit()?,
            parse(declaration("competing", "a\n", "b\n"))?
        ])
        .is_err()
    );
    rhino["undoBefore"] = json!(["rabbit"]);
    let mut data = "a\npub mod rabbit;\npub mod rhino;\nb\n".into();
    assert!(rabbit()?.undo("lib.rs", &mut data).is_err());
    let plan = order(vec![rabbit()?, parse(rhino)?])?;
    plan[0].undo("lib.rs", &mut data)?;
    assert_eq!(data, "a\npub mod rabbit;\nb\n");
    plan[1].undo("lib.rs", &mut data)?;
    assert_eq!(data, "a\nb\n");
    Ok(())
}
#[test]
fn whole_blob_overlap_requires_order_and_checks_intermediate_bytes() -> Result<()> {
    let first = || blob("first", "flight.rs", "old", "intermediate");
    let second = |before: &str| blob("second", "flight.rs", before, "current");
    assert_eq!(
        order(vec![first()?, blob("other", "lib.rs", "a", "b")?])?.len(),
        2
    );
    assert!(order(vec![first()?, second("intermediate")?]).is_err());
    for preimage in ["intermediate", "forged"] {
        let mut a = first()?;
        a.after.push("second".into());
        let plan = order(vec![a, second(preimage)?])?;
        let mut data = "current".into();
        assert!(plan[1].undo("flight.rs", &mut data).is_err());
        plan[0].undo("flight.rs", &mut data)?;
        assert_eq!(data, preimage);
        let result = plan[1].undo("flight.rs", &mut data);
        if preimage == "forged" {
            assert!(result.is_err());
        } else {
            result?;
            assert_eq!(data, "old");
        }
    }
    Ok(())
}
