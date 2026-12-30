//! Local evidence is valid only for the measured environment and identical inputs.
//! The versioned summary never supplies execution or coverage evidence.
use super::*;
use std::{io::Write, path::Component};

pub(super) fn within(base: &Path, name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(format!("unsafe replay path {name}").into());
    }
    let full = base.join(path);
    if full.canonicalize()? != full || !full.is_file() {
        return Err(format!("redirected or missing input {name}").into());
    }
    Ok(full)
}
pub(super) fn inventory() -> Result<Hashes> {
    let base = root().canonicalize()?;
    let out = Command::new("git")
        .current_dir(&base)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo",
            "assets/fleet",
            "assets/legacy",
            "crates/meridian-geometry",
            "integration/sh*",
            "tools/xtask/Cargo.toml",
            "tools/xtask/Cargo.lock",
            "tools/xtask/fleet.json",
            "tools/xtask/src",
            "tools/fixtures",
            ".github/scripts/macos_toolchain.sh",
        ])
        .output()?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err("cannot enumerate hull inputs".into());
    }
    let mut files = Hashes::new();
    let mut pins = BTreeSet::new();
    for name in std::str::from_utf8(&out.stdout)?
        .split('\0')
        .filter(|v| !v.is_empty())
    {
        let raw = fs::read(within(&base, name)?)?;
        if name.ends_with("/CRITERIA.json") {
            let c = parse(&raw)?;
            if let Some(m) = c["replayPins"].as_object() {
                pins.extend(m.keys().cloned())
            }
        }
        files.insert(name.into(), sha(&raw));
    }
    for key in pins {
        if !files.contains_key(&key) {
            files.insert(key.clone(), sha(&fs::read(within(&base, &key)?)?));
        }
    }
    Ok(files)
}
fn owner(path: &str) -> Option<&str> {
    let name = path
        .strip_prefix("integration/")
        .or_else(|| path.strip_prefix("assets/fleet/"))?;
    let id = name.get(..5)?;
    (id.starts_with("sh")
        && id.as_bytes()[2..].iter().all(u8::is_ascii_digit)
        && matches!(name.as_bytes().get(5), Some(b'/' | b'-')))
    .then_some(id)
}
fn digest(data: &impl serde::Serialize) -> Result<String> {
    Ok(sha(&serde_json::to_vec(data)?))
}
fn groups(files: &Hashes, consumers: &BTreeMap<String, BTreeSet<String>>) -> Result<Hashes> {
    let mut shared = BTreeMap::new();
    let mut local = BTreeMap::<&str, BTreeMap<&str, &str>>::new();
    for (path, hash) in files {
        if let Some(id) = owner(path) {
            local.entry(id).or_default().insert(path, hash);
        } else {
            shared.insert(path, hash);
        }
        if let Some(owners) = consumers.get(path) {
            for id in owners {
                local.entry(id).or_default().insert(path, hash);
            }
        }
    }
    let shared = digest(&shared)?;
    local
        .into_iter()
        .map(|(id, inputs)| Ok((id.into(), digest(&(&shared, inputs))?)))
        .collect()
}
fn keys(files: &Hashes) -> Result<Hashes> {
    let mut consumers = BTreeMap::<String, BTreeSet<String>>::new();
    for path in files.keys().filter(|p| p.ends_with("/CRITERIA.json")) {
        if let Some(id) = owner(path) {
            let v = parse(&fs::read(root().join(path))?)?;
            for pins in [
                &v["replayPins"],
                &v["independentReplay"]["tools"],
                &v["independentReplay"]["fixtures"],
            ] {
                if let Some(m) = pins.as_object() {
                    for name in m.keys() {
                        consumers
                            .entry(name.clone())
                            .or_default()
                            .insert(id.to_owned());
                    }
                }
            }
        }
    }
    groups(files, &consumers)
}
fn environment() -> Result<String> {
    let version = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg("-vV")
        .output()?;
    if !version.status.success() {
        return Err("cannot identify compiler".into());
    }
    let flags = env::vars()
        .filter(|(k, _)| k.ends_with("RUSTFLAGS") || k.starts_with("CARGO_PROFILE_"))
        .collect::<Hashes>();
    digest(&(version.stdout, flags, env::consts::OS, env::consts::ARCH))
}
fn record(keys: &Hashes, work: &Work) -> Result<Value> {
    let mut records = json!({});
    for (id, rows) in work {
        let input = keys.get(id).ok_or("unknown hull inputs")?;
        let inputs = digest(&json!({id:input}))?;
        let mut passed = json!({});
        for row in rows {
            if passed.get(&row.name).is_some() {
                return Err("duplicate measurement".into());
            }
            passed[&row.name] = match &row.measured {
                Some(actual) => {
                    json!({"inputs":inputs,"output":actual,"reference":row.digest,"comparison":"certified-bounds"})
                }
                None => json!({"inputs":inputs,"output":row.digest}),
            };
        }
        records[id] = json!({"inputSHA256":input,"passed":passed});
    }
    Ok(records)
}
fn restored(bytes: &[u8], platform: &str) -> Option<Value> {
    let mut archive = parse(bytes).ok()?;
    if archive["environment"] != platform
        || archive["checksum"] != digest(&(platform, &archive["results"])).ok()?
    {
        return None;
    }
    Some(archive["results"].take())
}
fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or("no parent for hull record")?;
    fs::create_dir_all(parent)?;
    if path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return Err("unsafe replay output".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub(super) fn run(
    args: &[String],
    files: Hashes,
    mut work: Work,
    runners: &Binaries,
    workers: usize,
) -> Result<()> {
    let platform = environment()?;
    let mut write = false;
    let mut parity = false;
    let mut cache = None;
    let mut selected = false;
    match args {
        [] => {}
        [flag] if flag == "--parity" => parity = true,
        [flag] if flag == "--record" => write = true,
        [flag, c, path] if flag == "--record" && c == "--cache" => {
            write = true;
            cache = Some(PathBuf::from(path));
        }
        [flag, path] if flag == "--cache" => cache = Some(PathBuf::from(path)),
        _ => {
            select(&mut work, args)?;
            selected = true;
        }
    }
    let keys = keys(&files)?;
    let results = record(&keys, &work)?;
    let n = work.len();
    let count: usize = work.values().map(Vec::len).sum();
    if !write
        && let Some(prev) = cache
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|data| restored(&data, &platform))
    {
        work.retain(|id, _| prev[id] != results[id]);
    }
    if !work.is_empty() {
        execute(&work, runners, workers)?;
        if parity {
            execute(&work, runners, 1)?;
        }
        if !selected {
            check(
                "Onager",
                Command::new(&runners.measure)
                    .current_dir(root())
                    .arg("--onager"),
            )?;
        }
    }
    if files != inventory()? || platform != environment()? {
        return Err("hull inputs changed during replay".into());
    }
    let stored = root().join("tools/xtask/hull-results.json");
    let mut bytes = serde_json::to_vec_pretty(&results)?;
    bytes.push(b'\n');
    if write {
        save(&stored, &bytes)?;
    }
    if let Some(path) = cache {
        if fs::read(stored)? != bytes {
            return Err("stale numerical summary, run make hull-receipts".into());
        }
        let payload = json!({"environment":platform,"results":results,"checksum":digest(&(&platform,&results))?});
        let data = serde_json::to_vec(&payload)?;
        if restored(&data, &platform).as_ref() != Some(&results) {
            return Err("failed to verify replay evidence".into());
        }
        save(&path, &data)?;
    }
    eprintln!(
        "Checked {count} reports, measured {} hulls, reused {}",
        work.len(),
        n - work.len()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_and_cross_hull_inputs_only_invalidate_dependants() -> Result<()> {
        let source = "assets/fleet/sh137/mesh";
        let other = "integration/sh138-class/CRITERIA.json";
        let shared = "tools/xtask/src/fleet.rs";
        let files = Hashes::from_iter(
            [source, other, shared, "assets/fleet/sh003/b"].map(|key| (key.into(), "a".into())),
        );
        let change = |key: &str, pinned: bool| -> Result<Vec<String>> {
            let consumers = if pinned {
                BTreeMap::from([(source.into(), BTreeSet::from(["sh138".into()]))])
            } else {
                BTreeMap::new()
            };
            let old = groups(&files, &consumers)?;
            let mut copy = files.clone();
            copy.insert(key.into(), "b".into());
            let new = groups(&copy, &consumers)?;
            Ok(old
                .into_iter()
                .filter_map(|(id, v)| (new[&id] != v).then_some(id))
                .collect())
        };
        assert_eq!(change(source, false)?, ["sh137"]);
        assert_eq!(change(source, true)?, ["sh137", "sh138"]);
        assert_eq!(change(shared, true)?, ["sh003", "sh137", "sh138"]);
        Ok(())
    }
    #[test]
    fn corrupt_or_stale_evidence_is_never_reused() -> Result<()> {
        let key = "mac";
        let results = json!({"sh123":{"inputSHA256":"i","passed":{"hull":{"output":"r"}}}});
        let mut envelope =
            json!({"environment":key,"results":results,"checksum":digest(&(key,&results))?});
        let bytes = serde_json::to_vec(&envelope)?;
        assert_eq!(restored(&bytes, key), Some(results));
        assert!(restored(&bytes, "other").is_none());
        assert!(restored(&bytes[1..], key).is_none());
        envelope["results"]["sh123"]["passed"]["hull"]["output"] = json!("changed");
        assert!(restored(&serde_json::to_vec(&envelope)?, key).is_none());
        Ok(())
    }
    #[test]
    fn paths_are_local_and_evidence_publish_is_atomic() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let base = dir.path().canonicalize()?;
        let file = base.join("proof");
        save(&file, b"known")?;
        assert_eq!(within(&base, "proof")?, file);
        assert!(within(&base, "../proof").is_err());
        assert!(within(&base, file.to_str().ok_or("path")?).is_err());
        assert!(within(&base, "absent").is_err());
        #[cfg(unix)]
        {
            let link = base.join("redirect");
            std::os::unix::fs::symlink(&file, &link)?;
            assert!(within(&base, "redirect").is_err());
            assert!(save(&link, b"changed").is_err());
            assert_eq!(fs::read(file)?, b"known");
        }
        Ok(())
    }
}
