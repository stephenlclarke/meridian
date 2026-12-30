//! Inputs to the local Mac package. Keep the Git path bytes in the digest.
use crate::Result;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsStr,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
};

mod notices;
mod reports;
#[cfg(test)]
mod tests;

fn git(root: &Path, args: &[&str]) -> Result<BTreeSet<PathBuf>> {
    let out = Command::new("git").current_dir(root).args(args).output()?;
    if !out.status.success() {
        return Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(out
        .stdout
        .split(|&c| c == 0)
        .filter(|name| !name.is_empty())
        .map(|name| PathBuf::from(OsStr::from_bytes(name)))
        .collect())
}

fn fingerprint(root: &Path) -> Result<String> {
    let paths = git(
        root,
        &[
            "ls-files",
            "-z",
            "--modified",
            "--deleted",
            "--others",
            "--exclude-standard",
        ],
    )?;
    let staged = git(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
        ],
    )?;
    // PathBuf compares components. The old receipt sorted the raw Git names.
    let mut names: Vec<_> = paths.union(&staged).map(|p| p.as_os_str()).collect();
    names.sort_unstable_by_key(|p| p.as_bytes());
    let state = if names.is_empty() { "clean" } else { "dirty" };
    let mut digest = Sha256::new();
    for name in names {
        digest.update(name.as_bytes());
        digest.update([0]);
        let path = root.join(name);
        match path.symlink_metadata() {
            Ok(m) if m.is_symlink() => {
                digest.update(b"link\0");
                digest.update(path.read_link()?.as_os_str().as_bytes());
                digest.update([0]);
            }
            Ok(m) if m.is_file() => {
                let hash = Sha256::digest(fs::read(path)?);
                digest.update(b"file\0");
                digest.update(hash);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => digest.update(b"missing\0"),
            Err(e) => return Err(e.into()),
            _ => return Err(format!("unsupported Dev source path {name:?}").into()),
        }
    }
    let hex: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(format!("{state}:{hex}"))
}

fn target_dir(root: &Path, path: &Path) -> Result<PathBuf> {
    // Resolve existing ancestors before testing paths which Cargo has yet to create.
    let mut target = root.to_owned();
    for part in path.components() {
        target.push(part);
        if target.symlink_metadata().is_ok() {
            target = target.canonicalize()?;
        } else if part == std::path::Component::ParentDir {
            target.pop();
            target.pop();
        }
    }
    if target == root || target.as_os_str().as_bytes().contains(&b'\n') {
        return Err("invalid Dev build directory".into());
    }
    if let Ok(rel) = target.strip_prefix(root) {
        let rel = format!("{}/", rel.to_str().ok_or("invalid target path")?);
        let ignored = Command::new("git")
            .current_dir(root)
            .args(["check-ignore", "-q", "--no-index", "--", &rel])
            .status()?;
        if !ignored.success()
            || !git(root, &["--literal-pathspecs", "ls-files", "-z", "--", &rel])?.is_empty()
        {
            return Err("use an ignored target directory or one outside the checkout".into());
        }
    }
    Ok(target)
}

pub fn run(args: &[String]) -> Result<()> {
    let root = env::current_dir()?.canonicalize()?;
    match args {
        [op, rest @ ..] if op == "reports" => reports::run(rest)?,
        [op] if op == "fingerprint" => println!("{}", fingerprint(&root)?),
        [op, path] if op == "target" => {
            println!("{}", target_dir(&root, Path::new(path))?.display())
        }
        [op, path] if op == "notices" => notices::stage(&root, Path::new(path))?,
        [op] if op == "version" => println!(
            "{}",
            workspace_version(&fs::read_to_string(root.join("Cargo.toml"))?)?
        ),
        _ => return Err("dev fingerprint | version | target PATH | notices PATH | reports".into()),
    }
    Ok(())
}

fn workspace_version(text: &str) -> Result<String> {
    let manifest = toml::from_str::<toml::Table>(text)?;
    Ok(manifest
        .get("workspace")
        .and_then(|w| w.get("package"))
        .and_then(|p| p.get("version"))
        .and_then(toml::Value::as_str)
        .ok_or("missing workspace version")?
        .to_owned())
}
