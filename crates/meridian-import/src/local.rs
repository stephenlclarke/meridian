//! Read fixed, local Git objects without inherited selectors, replacements or lazy fetch.
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

fn command(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir).arg("--no-replace-objects");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_NO_LAZY_FETCH", "1");
    cmd
}
fn query(dir: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let out = command(dir).args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&out.stderr)));
    }
    Ok(out.stdout)
}
fn line(mut bytes: Vec<u8>) -> io::Result<Vec<u8>> {
    if bytes.pop() != Some(b'\n') {
        return Err(io::Error::other("missing Git path terminator"));
    }
    #[cfg(windows)]
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    Ok(bytes)
}
pub struct Repository(PathBuf);
impl Repository {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let dir = dir.canonicalize()?;
        if !dir.is_dir() {
            return Err(io::Error::other("expected repository directory"));
        }
        let flag = match line(query(&dir, &["rev-parse", "--is-bare-repository"])?)?.as_slice() {
            b"true" => "--absolute-git-dir",
            b"false" => "--show-toplevel",
            _ => return Err(io::Error::other("invalid repository type")),
        };
        let name = line(query(&dir, &["rev-parse", flag])?)?;
        #[cfg(unix)]
        let root = {
            use std::os::unix::ffi::OsStringExt;
            PathBuf::from(std::ffi::OsString::from_vec(name))
        };
        #[cfg(not(unix))]
        let root = PathBuf::from(String::from_utf8(name).map_err(io::Error::other)?);
        if root.canonicalize()? != dir {
            return Err(io::Error::other("choose the repository root"));
        }
        Ok(Self(dir))
    }
    pub fn blob(&self, revision: &str, path: &str) -> io::Result<Vec<u8>> {
        if !(revision == "HEAD"
            || revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit()))
            || path.is_empty()
            || path.split('/').any(|p| matches!(p, "" | "." | ".."))
            || path.contains([':', '\\'])
        {
            return Err(io::Error::other("invalid blob specification"));
        }
        query(
            &self.0,
            &["cat-file", "blob", "--", &format!("{revision}:{path}")],
        )
    }
}
