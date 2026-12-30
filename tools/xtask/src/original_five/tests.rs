use super::*;
#[test]
fn frozen_terminal_and_mutations() -> Result<()> {
    let mut cases = vec![];
    for id in IDS {
        cases.push(load(
            &crate::root().join(format!("{BASE}/integration/live-overlap/{id}-CASE.json")),
        )?)
    }
    let mut t = json!({"cases":cases,"declaredBodies":25,"all171Accepted":false,"nativeAcceptance":false,"status":"ORIGINAL_GEOMETRY_BLOCKERS_RETAINED","bodiesPass":5,"bodiesRefused":5,"bodiesFail":0,"bodiesUnrun":15});
    terminal::validate(&t, 1)?;
    assert!(terminal::validate(&t, 0).is_err());
    for (k, value) in [
        ("bodiesRefused", json!(4)),
        ("nativeAcceptance", json!(true)),
        ("status", json!("complete")),
    ] {
        let mut v = t.clone();
        v[k] = value;
        assert!(terminal::validate(&v, 1).is_err())
    }
    for (path, value) in [
        ("/completeCandidateReturned", json!(true)),
        ("/failure/kind", json!("Degenerate")),
        ("/failure", Value::Null),
        ("/budgetRejection/requiredMemberships", json!(100000)),
        ("/budgetRejection/operationsAfter", json!(1)),
        ("/budgetRejection/operationBase", json!(1)),
        ("/budgetRejection/retainedBeforeCleanup", json!(100000)),
        ("/budgetRejection/attemptedScratch", json!(0)),
        ("/limits/triangles", json!(513)),
        ("/bodies/1/status", json!("FAIL")),
        ("/bodies/2/status", json!("PASS")),
        ("/bodies/3/chargedOperationDelta", json!(1)),
        ("/operations", json!(1)),
        ("/bodies/0/chargedOperationDelta", json!(true)),
        ("/peakAdmittedReservationMemberships", json!(100013)),
        ("/bodies/0/peakStorageAtBodyTerminal", json!(100001)),
    ] {
        let mut v = t.clone();
        *v["cases"][0].pointer_mut(path).ok_or("case path")? = value;
        assert!(terminal::validate(&v, 1).is_err(), "{path}");
    }
    t["cases"][0]["failure"]["kind"] = json!("InvalidInput");
    t["cases"][0]["bodies"][1]["status"] = json!("FAIL");
    t["bodiesFail"] = json!(1);
    t["bodiesRefused"] = json!(4);
    t["cases"][0]["peakStorageMemberships"] = json!(99981);
    t["cases"][0]["bodies"][1]["peakStorageAtBodyTerminal"] = json!(99981);
    terminal::validate(&t, 1)?;
    let d = tempfile::tempdir()?;
    let dir = d.path();
    fs::write(dir.join("EXECUTION-BINDING.json"), "test")?;
    for path in [
        "integration/WHOLE-FIVE-CRITERIA.json",
        "fixtures/ORIGINAL-BINDINGS.json",
    ] {
        let from = crate::root().join(BASE).join(path);
        fs::copy(&from, dir.join(from.file_name().ok_or("name")?))?;
    }
    save(&dir.join("TERMINAL.json"), &t)?;
    for row in array(&t["cases"])? {
        save(&dir.join(format!("{}-CASE.json", string(&row["id"])?)), row)?
    }
    let check = || results(&crate::root(), dir, &t, &dir.join("EXECUTION-BINDING.json"));
    check()?;
    fs::remove_file(dir.join("SH010-CASE.json"))?;
    assert!(check().is_err());
    fs::write(dir.join("ORIGINAL-BINDINGS.json"), "stale")?;
    assert!(check().is_err());
    Ok(())
}
#[test]
fn exact_source_tree() -> Result<()> {
    let root = crate::root();
    let mut names = BTreeSet::new();
    for dir in [
        format!("{BASE}/src"),
        "tools/xtask/src/original_five".into(),
    ] {
        files(&root, &root.join(dir), &mut names)?;
    }
    names.extend(
        [
            "Cargo.toml",
            "Cargo.lock",
            HOST,
            "tools/xtask/Cargo.toml",
            "tools/xtask/Cargo.lock",
        ]
        .map(str::to_owned),
    );
    for p in [
        "Cargo.toml",
        "tools/halfplane.rs",
        "integration/WHOLE-FIVE-CRITERIA.json",
        "fixtures/ORIGINAL-BINDINGS.json",
    ] {
        names.insert(format!("{BASE}/{p}"));
    }
    for id in IDS {
        names.insert(format!("{BASE}/fixtures/{id}.facets"));
    }
    let mut m = json!({"commit":"1".repeat(40),"tree":"2".repeat(40),"files":{}});
    for path in names {
        m["files"][&path] = json!(hash(&root.join(&path))?)
    }
    source(&root, &m)?;
    for name in [
        "src/certificate.rs",
        "src/section_arrangement.rs",
        "fixtures/SH016.facets",
    ] {
        let mut copy = m.clone();
        copy["files"]
            .as_object_mut()
            .ok_or("pins")?
            .remove(&format!("{BASE}/{name}"));
        assert!(source(&root, &copy).is_err());
    }
    for s in ["/tmp", "../escape"] {
        assert!(checked(&root, s).is_err())
    }
    m["files"][HOST] = json!("bad");
    assert!(source(&root, &m).is_err());
    Ok(())
}
