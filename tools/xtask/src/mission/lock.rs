use super::*;
const DIR: &str = "crates/meridian-missions/notices/shared-lock";
pub(super) fn metadata(bytes: &[u8]) -> Result<Value> {
    let meta: Value = serde_json::from_slice(bytes)?;
    let names = BTreeSet::from([
        "meridian-core",
        "meridian-desktop",
        "meridian-geometry",
        "meridian-hull-tool",
        "meridian-import",
        "meridian-mission-content",
        "meridian-missions",
    ]);
    let members = array(&meta["workspace_members"])?;
    let defaults = array(&meta["workspace_default_members"])?;
    let base = Path::new(string(&meta["workspace_root"])?).canonicalize()?;
    assert_that(
        members.len() == names.len()
            && defaults.len() == names.len()
            && members.iter().all(|id| defaults.contains(id)),
        "wrong default membership",
    )?;
    let mut unique = names.clone();
    for id in members {
        let mut pkgs = array(&meta["packages"])?.iter().filter(|p| &p["id"] == id);
        let pkg = pkgs.next().ok_or("package missing")?;
        let name = string(&pkg["name"])?;
        assert_that(
            pkgs.next().is_none()
                && unique.remove(name)
                && Path::new(string(&pkg["manifest_path"])?).canonicalize()?
                    == base.join("crates").join(name).join("Cargo.toml"),
            "unexpected membership",
        )?;
    }
    Ok(
        json!({"members":names,"defaultMembers":names,"metadataSHA256":sha(bytes),"scope":"Supplied Cargo metadata membership only; not compilation or execution"}),
    )
}
fn id(v: &Value) -> Result<(&str, &str)> {
    Ok((string(&v["name"])?, string(&v["version"])?))
}
pub(super) fn verify(root: &Path) -> Result<Value> {
    let dir = root.join(DIR);
    let resolved = doc(dir.join("RESOLVED-DEPENDENCIES.json"))?;
    let class = doc(dir.join("VENDOR-CLASSIFICATION.json"))?;
    check(root, &resolved, &class, &fs::read(root.join("Cargo.lock"))?)
}
pub(super) fn check(root: &Path, data: &Value, class: &Value, raw: &[u8]) -> Result<Value> {
    assert_that(
        sha(raw) == data["binding"]["lockSHA256"],
        "lock catalogue stale",
    )?;
    let lock = crate::fleet::model(raw)?;
    let mut all = BTreeMap::new();
    for p in array(&lock["package"])? {
        assert_that(all.insert(id(p)?, p).is_none(), "duplicate locked identity")?
    }
    let total = all.len();
    for m in array(&data["workspaceMembers"])? {
        let (name, _) = id(m)?;
        let path = string(&m["manifestPath"])?;
        assert_that(
            all.remove(&id(m)?).is_some()
                && contained(root, path)? == root.join("crates").join(name).join("Cargo.toml"),
            "workspace identity changed",
        )?;
        pin(root, path, &m["manifestSHA256"], None)?
    }
    let mut refs = 0;
    let mut vendor = BTreeMap::new();
    let deps = array(&data["dependencies"])?;
    for d in deps {
        let key = id(d)?;
        let orig = all.remove(&key).ok_or("lock identities differ")?;
        match orig.get("source") {
            None => {
                vendor.insert(key, d);
            }
            Some(s) if string(s)?.starts_with("registry+") => assert_that(
                d["source"] == *s && d["archive"]["sha256"] == orig["checksum"],
                "archive identity",
            )?,
            _ => {}
        }
        for k in ["notices", "sourceEvidence", "canonicalTerms"] {
            if let Some(items) = d.get(k) {
                for item in array(items)? {
                    pin(
                        root,
                        string(&item["file"])?,
                        &item["sha256"],
                        item.get("bytes"),
                    )?;
                    refs += 1;
                }
            }
        }
    }
    assert_that(all.is_empty(), "missing identity")?;
    let base = root.join(MS);
    pin(&base, "vendor/meridian.patch", &class["patchSHA256"], None)?;
    for v in array(&class["packages"])? {
        let key = id(v)?;
        let d = vendor.remove(&key).ok_or("unclassified vendor")?;
        pin(
            &base,
            &format!("vendor/{}/Cargo.toml", key.0),
            &d["effectiveManifestSHA256"],
            None,
        )?;
        for f in array(&v["files"])? {
            pin(root, string(&f["path"])?, &f["sha256"], None)?;
            if f["classification"] == "BYTE_IDENTICAL_UPSTREAM" {
                assert_that(
                    f["upstreamSHA256"] == f["sha256"],
                    "upstream classification mismatch",
                )?
            }
        }
    }
    assert_that(vendor.is_empty(), "vendor missing")?;
    Ok(
        json!({"lockIdentities":total,"thirdPartyPackages":deps.len(),"retainedReferences":refs,"scope":"Factual source/notice custody, not legal or execution clearance"}),
    )
}
