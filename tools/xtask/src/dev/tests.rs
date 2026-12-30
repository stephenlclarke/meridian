use super::*;
use crate::fleet::sha;
use std::os::unix::fs::symlink;
const DEP: &str = "crates/meridian-missions/notices/example/LICENSE";
const MANIFEST: &str = "crates/meridian-missions/notices/DEPENDENCIES.json";
const NEW: &str = "crates/meridian-missions/notices/new-package/LICENSE";
const INITIAL: [&str; 5] = [
    "LICENSE",
    DEP,
    "assets/fleet/sh001/LICENSE",
    "assets/fleet/sh001/VISUAL-PROVENANCE.json",
    "assets/fleet/sh001/TEXTURE-SOURCE.json",
];
const FLEET: [&str; 2] = [
    "assets/fleet/sh015/LICENSE",
    "assets/fleet/sh015/resource.toml",
];

fn put(root: &Path, name: &str) -> Result<()> {
    let p = root.join(name);
    fs::create_dir_all(p.parent().ok_or("missing parent")?)?;
    fs::write(p, name)?;
    Ok(())
}

fn fixture() -> Result<tempfile::TempDir> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    git(&root, &["init", "-q"])?;
    for path in notices::MANDATORY.into_iter().chain(INITIAL) {
        put(&root, path)?;
    }
    fs::write(root.join(".gitignore"), "/target/\n")?;
    git(&root, &["add", "--all"])?;
    git(
        &root,
        &[
            "-c",
            "user.name=Notice Test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-qm",
            "notices",
            "--no-gpg-sign",
        ],
    )?;
    Ok(tmp)
}

fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            walk(root, &p, found)?;
        } else {
            found.insert(p.strip_prefix(root)?.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

#[test]
fn dev_notices_include_current_fleet_audio_and_tracked_dependency_records() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path().canonicalize()?;
    for p in FLEET.into_iter().chain([
        NEW,
        "assets/fleet/sh001/engineering.json",
        "crates/meridian-missions/notices/local-backup.txt",
    ]) {
        put(&root, p)?;
    }
    let manifest = serde_json::json!({"dependencies":[{"notices":[{"file":"notices/new-package/LICENSE","sha256":sha(NEW.as_bytes())}]}]});
    fs::write(root.join(MANIFEST), manifest.to_string())?;
    git(&root, &["add", MANIFEST])?;
    let out = root.join("ready/Notices");
    notices::stage(&root, &out)?;
    let expected: BTreeSet<_> = notices::MANDATORY
        .into_iter()
        .chain(INITIAL)
        .chain(FLEET)
        .chain([NEW, MANIFEST])
        .map(String::from)
        .collect();
    let mut actual = BTreeSet::new();
    walk(&out, &out, &mut actual)?;
    assert_eq!(actual, expected);
    for name in &actual {
        assert_eq!(fs::read(out.join(name))?, fs::read(root.join(name))?);
    }
    let bad = root.join("incomplete/Notices");
    for n in [INITIAL[2], DEP, notices::MANDATORY[1]] {
        fs::remove_file(root.join(n))?;
        let e = notices::stage(&root, &bad)
            .err()
            .ok_or("missing notice accepted")?;
        assert!(e.to_string().contains(n));
        assert!(!root.join("incomplete").exists());
        put(&root, n)?;
    }
    fs::write(root.join(NEW), "different bytes")?;
    assert!(notices::stage(&root, &bad).is_err());
    git(&root, &["add", NEW])?;
    assert!(notices::stage(&root, &bad).is_err());
    fs::remove_file(root.join(NEW))?;
    assert!(notices::stage(&root, &bad).is_err());
    assert!(!bad.exists());
    Ok(())
}

#[test]
fn dev_notices_reject_staged_removal_of_mandatory_source_files() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path().canonicalize()?;
    for n in notices::MANDATORY.into_iter().chain([DEP]) {
        git(&root, &["rm", "-q", "--", n])?;
        let bad = root.join("incomplete/Notices");
        let e = notices::stage(&root, &bad)
            .err()
            .ok_or("accepted staged removal")?;
        assert!(e.to_string().contains(n));
        assert!(!root.join("incomplete").exists());
        git(&root, &["restore", "--staged", "--worktree", "--", n])?;
    }
    notices::stage(&root, &root.join("ready/Notices"))?;
    let audio = notices::MANDATORY[1];
    assert_eq!(
        fs::read_to_string(root.join("ready/Notices").join(audio))?,
        audio
    );
    Ok(())
}

#[test]
fn target_and_notice_paths_stay_in_bounds() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path().canonicalize()?;
    assert!(target_dir(&root, &root).is_err());
    assert!(target_dir(&root, Path::new("crates")).is_err());
    assert_eq!(
        target_dir(&root, Path::new("target/dev"))?,
        root.join("target/dev")
    );
    symlink(root.join("crates"), root.join("target"))?;
    assert!(target_dir(&root, Path::new("target")).is_err());
    fs::remove_file(root.join(DEP))?;
    symlink(root.join("LICENSE"), root.join(DEP))?;
    assert!(notices::stage(&root, &root.join("ready")).is_err());
    Ok(())
}

#[test]
fn fingerprint_counts_raw_changes_once() -> Result<()> {
    let tmp = fixture()?;
    let root = tmp.path().canonicalize()?;
    assert_eq!(fingerprint(&root)?, format!("clean:{}", sha(b"")));
    fs::remove_file(root.join("LICENSE"))?;
    fs::write(root.join("z"), "first")?;
    git(&root, &["add", "z"])?;
    fs::write(root.join("z"), "second")?;
    symlink("nowhere", root.join("a"))?;
    let mut bytes = b"LICENSE\0missing\0a\0link\0nowhere\0z\0file\0".to_vec();
    bytes.extend_from_slice(&Sha256::digest(b"second"));
    assert_eq!(fingerprint(&root)?, format!("dirty:{}", sha(&bytes)));
    Ok(())
}

#[test]
fn dev_version_comes_from_a_complete_workspace_document() -> Result<()> {
    assert_eq!(
        workspace_version(
            "[workspace]\nmembers = ['crates/*']\n[workspace.package]\nversion = '1.2.3'\n[profile.dev]\nopt-level=1"
        )?,
        "1.2.3"
    );
    assert!(workspace_version("[package]\nversion='9'").is_err());
    Ok(())
}
