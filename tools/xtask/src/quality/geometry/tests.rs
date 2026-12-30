use super::*;

const FILE: &str = "crates/meridian-geometry/src/lib.rs";
const OTHER: &str = "SF:/crates/other.rs\nDA:1,1\nend_of_record\n";

fn fixture() -> Result<(tempfile::TempDir, std::path::PathBuf, String)> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().canonicalize()?;
    fs::create_dir_all(dir.join(PREFIX).join("src"))?;
    fs::create_dir(dir.join("coverage"))?;
    fs::write(dir.join(FILE), "")?;
    let data = format!("SF:{}/{FILE}\nDA:2,4\n{END}", dir.display());
    Ok((temp, dir, data))
}

#[test]
fn restore_rebinds_only_independent_geometry_files() -> Result<()> {
    let (_guard, root, data) = fixture()?;
    let (_second, target, rebound) = fixture()?;
    let cache = root.join("receipt");
    store(&root, &cache, "key", &format!("{OTHER}{data}"))?;
    assert!(restore(&target, &cache, "unknown").is_none());
    assert_eq!(restore(&target, &cache, "key"), Some(rebound));
    fs::write(
        &cache,
        fs::read_to_string(&cache)?.replace("DA:2,4", "DA:2,5"),
    )?;
    assert!(restore(&target, &cache, "key").is_none());
    Ok(())
}

#[test]
fn real_include_spelling_is_preserved_without_allowing_escapes() -> Result<()> {
    let (_guard, root, data) = fixture()?;
    let cache = root.join("receipt");
    let reference = data.replace("/src/", "/src/../src/");
    store(&root, &cache, "key", reference.trim_end())?;
    assert_eq!(restore(&root, &cache, "key"), Some(reference));
    let other = root.join("crates/other.rs");
    fs::write(&other, "")?;
    assert!(
        store(
            &root,
            &cache,
            "key",
            &data.replace("src/lib.rs", "../other.rs")
        )
        .is_err()
    );
    #[cfg(unix)]
    {
        fs::remove_file(root.join(FILE))?;
        std::os::unix::fs::symlink(other, root.join(FILE))?;
        assert!(restore(&root, &cache, "key").is_none());
    }
    Ok(())
}

#[test]
fn every_miss_measures_workspace_and_hits_exclude_geometry_only() -> Result<()> {
    let (_guard, root, data) = fixture()?;
    let cache = root.join("receipt");
    let report = root.join("coverage/lcov.info");
    for (key, expected) in [("key", false), ("key", true), ("changed", false)] {
        measure(
            &root,
            &cache,
            || Ok(key.into()),
            |reuse| {
                assert_eq!(reuse, expected);
                let result = if reuse {
                    OTHER.trim_end().to_owned()
                } else {
                    format!("{OTHER}{data}")
                };
                fs::write(&report, &result)?;
                Ok(result)
            },
        )?;
        assert_eq!(fs::read_to_string(&report)?, format!("{OTHER}{data}"));
    }
    Ok(())
}

#[test]
fn only_old_unmeasured_detached_geometry_can_be_replaced() -> Result<()> {
    let (_guard, root, data) = fixture()?;
    let new = root.join("dev-macos.new/source");
    let empty = format!(
        "SF:{}/dev-macos.old/source/{FILE}\nDA:2,0\nLH:0\n{END}",
        root.display()
    );
    assert_eq!(
        combine(&new, &format!("{OTHER}{empty}"), &data)?,
        format!("{OTHER}{data}")
    );
    for row in [
        empty.replace("2,0", "2,1"),
        empty.replace(".old/", ".new/"),
        empty.replace("dev-macos.old", "unknown"),
        empty.replace("LH:0", "LH:1"),
        empty.replace("LH:0", "LH:0\nFNDA:1,hit"),
    ] {
        assert!(combine(&new, &row, &data).is_err());
    }
    Ok(())
}

#[test]
fn unmeasured_or_failed_run_cannot_publish() -> Result<()> {
    let (_guard, root, data) = fixture()?;
    let cache = root.join("receipt");
    assert!(store(&root, &cache, "key", OTHER).is_err());
    assert!(store(&root, &cache, "key", &data.replace("2,4", "2,0")).is_err());
    assert!(
        measure(
            &root,
            &cache,
            || Ok("key".into()),
            |_| Err("cargo failed".into())
        )
        .is_err()
    );
    let index = std::cell::Cell::new(0);
    assert!(
        measure(
            &root,
            &cache,
            || Ok(index.replace(1).to_string()),
            |_| Ok(data)
        )
        .is_err()
    );
    assert!(!cache.exists());
    Ok(())
}

#[test]
fn committed_summary_preserves_original_numerical_inventory() -> Result<()> {
    let results: Value = serde_json::from_str(include_str!("../../../hull-results.json"))?;
    let records = results
        .as_object()
        .ok_or("missing numerical hull records")?;
    assert!(records.len() >= 131);
    let mut checks = std::collections::BTreeSet::new();
    let digest = |v: &Value| {
        v.as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    };
    for (hull, record) in records {
        assert!(
            hull.starts_with("sh")
                && hull.len() == 5
                && hull[2..].bytes().all(|b| b.is_ascii_digit())
        );
        assert!(digest(&record["inputSHA256"]));
        let passed = record["passed"].as_object().ok_or("missing measurements")?;
        assert!(!passed.is_empty());
        for (name, proof) in passed {
            assert!(digest(&proof["inputs"]));
            assert!(proof["output"] == "passed" || digest(&proof["output"]));
            checks.insert(name);
        }
    }
    assert!(checks.len() >= 455);
    Ok(())
}
