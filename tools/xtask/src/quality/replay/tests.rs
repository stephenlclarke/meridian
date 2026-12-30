use super::*;

#[test]
fn old_receipt_inventory_and_extra_modes_are_complete() -> Result<()> {
    let full = catalogue(CASES)?;
    assert_eq!(full.len(), 113);
    assert_eq!(full.values().map(BTreeMap::len).sum::<usize>(), 417);
    let contact = full
        .values()
        .flat_map(BTreeMap::keys)
        .filter(|name| {
            name.ends_with("CONTACT-RESULT.json") || name.as_str() == "STATION-CONTACT.json"
        })
        .count();
    assert_eq!(contact, 111);
    let profiles = full.values().collect::<BTreeSet<_>>();
    assert_eq!(profiles.len(), 19);
    assert_eq!(full["sh055-condor"].len(), 5);
    assert_eq!(full["sh032-panther-explorer"].len(), 4);
    assert!(
        catalogue(br#"[{"hulls":["sh001-a","sh001-b"],"reports":{"file":"duplicate"}}]"#).is_err()
    );
    assert!(catalogue(br#"[{"hulls":["sh001-a"],"reports":{"file":"a","file":"b"}}]"#).is_err());
    Ok(())
}

#[test]
fn rejected_before_dispatch() -> Result<()> {
    let name = "X.json";
    let folder = "sh001-fixture";
    let recipe = "measure --original {id}";
    let job = Job::new(folder, name, recipe, "expected")?;
    let reports = BTreeMap::from([(name.into(), recipe.into())]);
    let file = format!("integration/{}", job.name);
    let pins = Hashes::from([
        (file.clone(), "expected".into()),
        (job.source(), "script".into()),
        ("shared".into(), "pin".into()),
    ]);
    let mut c = json!({"byteReplay":{"commands":[job.declaration()]},"replayPins":pins});
    assert_eq!(pinned(folder, &c, &reports, &pins)?.len(), 1);
    for key in pins.keys() {
        let mut changed = pins.clone();
        changed.remove(key);
        assert!(pinned(folder, &c, &reports, &changed).is_err());
        changed.insert(key.clone(), "unexpected".into());
        assert!(pinned(folder, &c, &reports, &changed).is_err());
    }
    for bad in [
        json!([]),
        json!([job.declaration(), job.declaration()]),
        json!([job.declaration().replace("sh001", "sh002")]),
        json!([job.declaration(), "extra | cmp - path"]),
    ] {
        c["byteReplay"]["commands"] = bad;
        assert!(pinned(folder, &c, &reports, &pins).is_err());
    }
    assert!(Job::new(folder, "../X.json", recipe, "file").is_err());
    assert!(Job::new(folder, name, "sh --eval", "file").is_err());
    Ok(())
}
#[test]
fn matching_stdout_never_hides_failed_or_missing_worker() {
    let expected = b"exact\n";
    let digest = sha(expected);
    assert!(compare("sample", true, expected, expected, &digest).is_ok());
    assert!(compare("sample", false, expected, expected, &digest).is_err());
    assert!(compare("sample", true, b"exact\r\n", expected, &digest).is_err());
    assert!(compare("sample", true, b"", b"", &sha(b"")).is_err());
    assert!(compare("sample", true, expected, expected, "unmeasured").is_err());
}
#[test]
fn subsets_verify_all_inputs_and_partition_once() -> Result<()> {
    let all = jobs(&evidence::inventory()?)?;
    let count = all.values().map(Vec::len).sum::<usize>();
    let mut distinct = BTreeSet::new();
    for i in 0..4 {
        let mut part = all.clone();
        select(&mut part, &["--shard".into(), i.to_string(), "4".into()])?;
        for job in part.values().flatten() {
            assert!(distinct.insert(job.name.clone()));
        }
    }
    assert_eq!(distinct.len(), count);
    assert!(
        select(
            &mut all.clone(),
            &["--shard".into(), "1".into(), "1".into()]
        )
        .is_err()
    );
    assert!(select(&mut all.clone(), &["--hull".into(), "sh999".into()]).is_err());
    let mut mac = all.clone();
    select(&mut mac, &["--macos".into()])?;
    for id in ["sh036", "sh041", "sh066", "sh105", "sh106"] {
        assert!(mac.contains_key(id));
    }
    for (id, rows) in &all {
        if rows.iter().any(|j| j.args[0] == "art") {
            assert!(mac.contains_key(id));
        }
    }
    Ok(())
}
