use super::*;
use sha1::{Digest, Sha1};
#[test]
fn archived_pack_bytes_and_both_registry_forms() -> Result<()> {
    let dir = root().join(MC);
    let m = doc(dir.join("SOURCE.json"))?;
    check_version(string(&m["sourceRevision"])?, string(&m["sourceTree"])?)?;
    assert!(check_version(REV, "unapproved").is_err());
    let mut raw = Files::from([(
        "LICENSE".into(),
        fs::read(dir.join("notices/ORIGINAL-L337-MIT.txt"))?,
    )]);
    for f in array(&m["files"])? {
        let b = fs::read(contained(&dir, string(&f["destination"])?)?)?;
        assert_eq!(sha(&b), f["sha256"]);
        raw.insert(string(&f["path"])?.into(), b);
    }
    // The reference-only declarations stand in for archived Swift in this test alone.
    for f in array(&m["referenceDefinitions"])? {
        raw.insert(
            string(&f["path"])?.into(),
            b"Reference-only fixture".to_vec(),
        );
    }
    for p in array(&m["packs"])? {
        if p["digest_basis"] == "OriginalGeometryRequired" {
            raw.insert(
                string(&p["digest_source"])?.into(),
                format!(
                    "{}\nstatic let digest = {}\n",
                    string(&p["definition"])?,
                    p["expected_legacy_digest"]
                )
                .into_bytes(),
            );
        }
    }
    let mut ids = BTreeMap::new();
    for (p, b) in &raw {
        let mut h = Sha1::new();
        h.update(format!("blob {}\0", b.len()));
        h.update(b);
        ids.insert(
            p.clone(),
            h.finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
        );
    }
    let out = Input {
        policy: policy()?,
        raw,
        ids,
    }
    .render()?;
    let generated = &out["src/generated.rs"];
    assert_eq!(
        sha(generated),
        "d940ab2156985e61ac95f4c2d65ba5361c8a9078341693d145f57aae11c02a1b"
    );
    assert_eq!(
        sha(&formatted(generated)?),
        sha(&fs::read(dir.join("src/generated.rs"))?)
    );
    for (k, v) in &out {
        if !matches!(k.as_str(), "src/generated.rs" | "SOURCE.json") {
            assert_eq!(fs::read(dir.join(k))?, *v)
        }
    }
    let mut actual: Value = serde_json::from_slice(&out["SOURCE.json"])?;
    assert!(!out["SOURCE.json"].contains(&b'\r'));
    let refs = array(&m["referenceDefinitions"])?;
    let incoming = array(&actual["referenceDefinitions"])?;
    assert!(
        refs.iter()
            .map(|v| &v["path"])
            .eq(incoming.iter().map(|v| &v["path"]))
    );
    actual["referenceDefinitions"] = m["referenceDefinitions"].clone();
    assert_eq!(
        sha(format!("{actual:#}\n").as_bytes()),
        sha(&fs::read(dir.join("SOURCE.json"))?)
    );
    Ok(())
}
