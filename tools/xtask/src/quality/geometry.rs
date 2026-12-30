//! Reuse only measured LCOV for the independent geometry crate on a clean tree.
use super::check;
use crate::{Result, fleet::sha};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Component, Path},
    process::Command,
};
use tempfile::NamedTempFile;

const PACKAGE: &str = "meridian-geometry";
const PREFIX: &str = "crates/meridian-geometry/";
const END: &str = "end_of_record\n";

fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(format!("{cmd:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(out.stdout)
}

fn fingerprint(toolchain: &str) -> Result<String> {
    if !output(Command::new("git").args(["status", "--porcelain"]))?.is_empty() {
        return Err("Geometry reuse requires a clean checkout".into());
    }
    let mut bytes = output(Command::new("git").args([
        "ls-files",
        "--stage",
        "-z",
        "--",
        PREFIX,
        "assets/fleet",
        "assets/legacy",
        "integration/sh*",
        "rust-toolchain.toml",
        "Cargo.lock",
        "**/Cargo.toml",
        "Cargo.toml",
        ".cargo",
        ".github/scripts/macos_toolchain.sh",
        ".github/scripts/macos_quality.sh",
        "tools/xtask/src",
        "tools/xtask/Cargo.lock",
    ]))?;
    let compiler = output(Command::new("rustup").args(["run", toolchain, "rustc", "-vV"]))?;
    if output(Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into())).arg("-vV"))?
        != compiler
    {
        return Err("Refusing Rust geometry evidence from an unpinned compiler".into());
    }
    bytes.extend(compiler);
    bytes.extend(output(Command::new("rustup").args([
        "run",
        toolchain,
        "cargo",
        "llvm-cov",
        "--version",
    ]))?);
    bytes.extend(output(Command::new("uname").arg("-srm"))?);
    #[cfg(target_os = "macos")]
    bytes.extend(output(Command::new("sw_vers").arg("-productVersion"))?);
    let flags: BTreeMap<_, _> = env::vars()
        .filter(|(name, _)| {
            [
                "RUSTFLAGS",
                "CARGO_PROFILE_",
                "CARGO_ENCODED_RUSTFLAGS",
                "CARGO_BUILD_RUSTFLAGS",
                "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS",
            ]
            .iter()
            .any(|p| name.starts_with(p))
        })
        .collect();
    serde_json::to_writer(&mut bytes, &flags)?;
    Ok(sha(&bytes))
}

// LLVM may spell include! paths as src/../fixtures. Preserve the spelling but
// reject a climb above the crate and any redirection via a symbolic link.
fn contained(root: &Path, relative: &str, live: bool) -> bool {
    let mut path = root.join(PREFIX);
    if live && path.canonicalize().ok().as_ref() != Some(&path) {
        return false;
    }
    let mut depth = 0;
    for part in Path::new(relative).components() {
        match part {
            Component::Normal(name) => {
                path.push(name);
                depth += 1;
            }
            Component::CurDir => continue,
            Component::ParentDir if depth > 0 => {
                path.pop();
                depth -= 1;
            }
            _ => return false,
        }
        if live && path.is_symlink() {
            return false;
        }
    }
    depth > 0
        && (!live
            || (path.is_file()
                && root.join(PREFIX).join(relative).canonicalize().ok() == Some(path)))
}

fn hit(line: &str) -> bool {
    let Some((tag, value)) = line.split_once(':') else {
        return false;
    };
    let count = match tag {
        "DA" => value
            .split_once(',')
            .and_then(|(n, count)| n.parse::<usize>().ok().map(|_| count)),
        "FNDA" | "FH" | "BRH" | "LH" => Some(value),
        _ => None,
    };
    count.is_some_and(|v| matches!(v.as_bytes().first(), Some(b'1'..=b'9')))
}

fn restore(root: &Path, cache: &Path, key: &str) -> Option<String> {
    if cache.is_symlink() {
        return None;
    }
    let evidence: Value = serde_json::from_slice(&fs::read(cache).ok()?).ok()?;
    let data = evidence["lcov"].as_str()?;
    if evidence["key"] != key
        || evidence["checksum"] != sha(format!("{key}{data}").as_bytes())
        || !data
            .lines()
            .any(|line| line.starts_with("DA:") && hit(line))
    {
        return None;
    }
    let mut rebound = String::new();
    for record in data.strip_suffix(END)?.split(END) {
        let source = record.strip_prefix("SF:")?.strip_prefix(PREFIX)?;
        let (path, _) = source.split_once('\n')?;
        if record.contains("\nSF:") || !contained(root, path, true) {
            return None;
        }
        rebound.push_str(&format!("SF:{}/{PREFIX}{source}{END}", root.display()));
    }
    Some(rebound)
}

fn records(report: &str) -> impl Iterator<Item = &str> {
    report
        .trim_end_matches('\n')
        .trim_end_matches("end_of_record")
        .split(END)
        .filter(|r| !r.is_empty())
}

fn store(root: &Path, cache: &Path, key: &str, report: &str) -> Result<()> {
    let base = format!("SF:{}/{PREFIX}", root.display());
    let mut data = String::new();
    for source in records(report).filter_map(|r| r.strip_prefix(&base)) {
        data.push_str(&format!("SF:{PREFIX}{source}{END}"));
    }
    let receipt = json!({"key":key,"lcov":data,"checksum":sha(format!("{key}{data}").as_bytes())});
    let mut tmp = NamedTempFile::new_in(cache.parent().ok_or("missing cache directory")?)?;
    serde_json::to_writer(tmp.as_file_mut(), &receipt)?;
    restore(root, tmp.path(), key).ok_or("Missing measured Rust geometry coverage")?;
    tmp.persist(cache)?;
    Ok(())
}

fn detached(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == "source")
        && path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n.to_string_lossy().starts_with("dev-macos."))
}

fn combine(root: &Path, fresh: &str, previous: &str) -> Result<String> {
    let mut result = String::new();
    for row in records(fresh) {
        let header = row.lines().next().ok_or("empty LCOV row")?;
        if row.contains("\nSF:") {
            return Err("Unexpected nested source".into());
        }
        if let Some((base, name)) = header.split_once(&format!("/{PREFIX}")) {
            let old = Path::new(base.strip_prefix("SF:").ok_or("invalid source")?);
            if old == root
                || !detached(root)
                || !detached(old)
                || old.ancestors().nth(2) != root.ancestors().nth(2)
                || !contained(old, name, false)
                || !row.lines().any(|line| line == "LH:0")
                || row.lines().any(hit)
            {
                return Err("Unrecognised or measured geometry overlap".into());
            }
            continue;
        }
        result.push_str(row);
        result.push_str(END);
    }
    result.push_str(previous);
    Ok(result)
}

pub(super) fn run(toolchain: &str, cache: &Path, cmd: &mut Command) -> Result<()> {
    let root = env::current_dir()?;
    let report = root.join("coverage/lcov.info");
    if root.join("coverage").is_symlink() || report.is_symlink() {
        return Err("unsafe coverage output".into());
    }
    measure(
        &root,
        cache,
        || fingerprint(toolchain),
        |reuse| {
            if reuse {
                cmd.args(["--exclude", PACKAGE]);
            }
            check("Rust coverage", cmd)?;
            Ok(fs::read_to_string(&report)?)
        },
    )
}

fn measure(
    root: &Path,
    cache: &Path,
    inputs: impl Fn() -> Result<String>,
    cargo: impl FnOnce(bool) -> Result<String>,
) -> Result<()> {
    let key = inputs()?;
    let prior = restore(root, cache, &key);
    let fresh = cargo(prior.is_some())?;
    if key != inputs()? {
        return Err("The Rust coverage source changed".into());
    }
    if let Some(data) = prior {
        fs::write(
            root.join("coverage/lcov.info"),
            combine(root, &fresh, &data)?,
        )?;
        println!("Reused Rust geometry coverage for {key}");
    } else {
        store(root, cache, &key, &fresh)?;
        println!("Measured Rust geometry coverage for {key}");
    }
    Ok(())
}
#[cfg(test)]
mod tests;
