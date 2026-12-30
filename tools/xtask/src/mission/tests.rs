use super::*;
#[test]
fn retained_inventory_and_frozen_cases() -> Result<()> {
    let dir = root().canonicalize()?;
    let report = verify(&dir, None)?;
    let bytes = fs::read(dir.join("Cargo.lock"))?;
    let lock = crate::fleet::model(&bytes)?;
    let pkgs = array(&lock["package"])?;
    let n = pkgs.len();
    let summary = &report["sharedLock"];
    assert_eq!(summary["lockIdentities"], n);
    assert_eq!(summary["thirdPartyPackages"], n - 7);
    assert!(index(&summary["retainedReferences"])? > n - 7);
    assert_eq!(report["frozenInvocationsAuthored"], 139);
    assert_eq!(report["originalSourcesChecked"], 0);
    assert!(index(&report["corpusPayloads"])? > 0 && index(&report["noticePackages"])? > 0);
    Ok(())
}
#[test]
fn stale_lock_package_notice_and_vendor_inputs_rejected() -> Result<()> {
    let dir = root().canonicalize()?;
    let src = dir.join(MS).join("notices/shared-lock");
    let data = doc(src.join("RESOLVED-DEPENDENCIES.json"))?;
    let class = doc(src.join("VENDOR-CLASSIFICATION.json"))?;
    let raw = fs::read(dir.join("Cargo.lock"))?;
    let mut corrupted = raw.clone();
    corrupted.push(b'\n');
    assert!(lock::check(&dir, &data, &class, &corrupted).is_err());
    let bad_hash = json!("0".repeat(64));
    let deps = array(&data["dependencies"])?;
    for name in ["cc", "mlua", "notice"] {
        let mut bad = data.clone();
        let n = deps
            .iter()
            .position(|x| {
                if name == "notice" {
                    x["notices"].as_array().is_some_and(|a| !a.is_empty())
                } else {
                    x["name"] == name
                }
            })
            .ok_or("missing case")?;
        let d = &mut bad["dependencies"][n];
        match name {
            "cc" => {
                assert_ne!(d["version"], "1.11.2");
                d["version"] = json!("1.11.2");
            }
            "mlua" => d["effectiveManifestSHA256"] = bad_hash.clone(),
            _ => d["notices"][0]["sha256"] = bad_hash.clone(),
        }
        assert!(lock::check(&dir, &bad, &class, &raw).is_err());
    }
    let mut bad = class.clone();
    bad["patchSHA256"] = bad_hash.clone();
    assert!(lock::check(&dir, &data, &bad, &raw).is_err());
    let packages = array(&class["packages"])?;
    let n = packages
        .iter()
        .position(|v| v["name"] == "mlua")
        .ok_or("missing mlua")?;
    let mut bad = class.clone();
    let files = bad["packages"][n]["files"].as_array_mut().ok_or("files")?;
    let item = files
        .iter_mut()
        .find(|v| v["path"] == "crates/meridian-missions/vendor/mlua/src/memory.rs")
        .ok_or("allocator missing")?;
    item["sha256"] = bad_hash;
    assert!(lock::check(&dir, &data, &bad, &raw).is_err());
    for duplicate in [false, true] {
        let mut bad = class.clone();
        let items = bad["packages"].as_array_mut().ok_or("list")?;
        if duplicate {
            items.push(packages[n].clone())
        } else {
            items.remove(n);
        }
        assert!(lock::check(&dir, &data, &bad, &raw).is_err())
    }
    Ok(())
}
