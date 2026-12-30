//! Publish the detached snapshot's measurements. Move the revision marker last.
use crate::{Result, fleet::sha};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

fn safe(base: &Path, name: &str) -> Result<PathBuf> {
    let mut file = base.to_owned();
    if name.is_empty() || base.canonicalize()? != base {
        return Err("unsafe report root".into());
    }
    for part in Path::new(name).components() {
        let Component::Normal(part) = part else {
            return Err("unsafe report path".into());
        };
        file.push(part);
        if file.is_symlink() {
            return Err(format!("redirected report {}", file.display()).into());
        }
    }
    Ok(file)
}

fn escaped(name: &str, path: &str) -> Result<String> {
    if name.ends_with(".json") {
        let text = serde_json::to_string(path)?;
        return Ok(text[1..text.len() - 1].to_owned());
    }
    if name.ends_with(".xml") {
        return Ok(path
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"));
    }
    Ok(path.to_owned())
}

fn rebind(input: &Path, from: &str, to: &str, stage: &Path, reports: &[String]) -> Result<()> {
    for file in reports {
        let dest = safe(stage, file)?;
        let text = fs::read_to_string(safe(input, file)?)?;
        if text.is_empty() {
            return Err(format!("Missing coverage measurements in {file}").into());
        }
        let mut tmp = NamedTempFile::new_in(dest.parent().ok_or("missing report directory")?)?;
        tmp.write_all(
            text.replace(&escaped(file, from)?, &escaped(file, to)?)
                .as_bytes(),
        )?;
        tmp.persist(dest)?;
    }
    Ok(())
}

fn publish(
    root: &Path,
    stage: &Path,
    commit: &str,
    revision: &str,
    manifest: &str,
    archive: &str,
    reports: &[String],
) -> Result<()> {
    let mut names = reports.to_vec();
    names.push(revision.into());
    for name in names.iter().map(String::as_str).chain([manifest, archive]) {
        safe(root, name)?;
        safe(stage, name)?;
    }
    fs::write(
        stage.join(revision),
        format!("{commit}\n{}\n", root.display()),
    )?;
    let mut proof = String::new();
    for name in &names {
        let digest = sha(&fs::read(stage.join(name))?);
        proof.push_str(&format!("{digest}  {name}\n"));
    }
    fs::write(stage.join(manifest), proof)?;
    let zip = stage.join("reports.zip");
    if zip.try_exists()? || zip.is_symlink() {
        return Err("existing archive".into());
    }
    let status = Command::new("/usr/bin/zip")
        .current_dir(stage)
        .env_remove("ZIPOPT")
        .env_remove("ZIP")
        .args(["-q", "-X", "reports.zip"])
        .args(&names)
        .arg(manifest)
        .status()?;
    if !status.success() {
        return Err("coverage packaging failed".into());
    }
    for file in reports {
        fs::rename(stage.join(file), root.join(file))?;
    }
    fs::rename(zip, root.join(archive))?;
    for file in [manifest, revision] {
        fs::rename(stage.join(file), root.join(file))?;
    }
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    match args {
        [op, from, to, stage, reports @ ..] if op == "rebind" && !reports.is_empty() => rebind(
            &std::env::current_dir()?,
            from,
            to,
            Path::new(stage),
            reports,
        ),
        [
            op,
            root,
            stage,
            commit,
            revision,
            manifest,
            archive,
            reports @ ..,
        ] if op == "publish" && !reports.is_empty() => publish(
            Path::new(root),
            Path::new(stage),
            commit,
            revision,
            manifest,
            archive,
            reports,
        ),
        _ => Err("expected reports rebind or publish and report paths".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_rebinding_preserves_json_xml_and_lcov() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().canonicalize()?;
        for (file, text, want) in [
            ("a.json", r#"{"a":"/a\"&/b"}"#, r#"{"a":"/c<d/b"}"#),
            ("a.xml", "/a\"&amp;/b", "/c&lt;d/b"),
            ("a.lcov", "SF:/a\"&/b", "SF:/c<d/b"),
        ] {
            fs::write(dir.join(file), text)?;
            rebind(&dir, "/a\"&", "/c<d", &dir, &[file.into()])?;
            assert_eq!(fs::read_to_string(dir.join(file))?, want);
        }
        Ok(())
    }
    #[test]
    fn redirected_and_empty_reports_refused() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().canonicalize()?;
        std::os::unix::fs::symlink(&dir, dir.join("link"))?;
        for name in ["link/a", "../a", "/a"] {
            assert!(safe(&dir, name).is_err());
        }
        fs::write(dir.join("empty"), "")?;
        assert!(rebind(&dir, "a", "b", &dir, &["empty".into()]).is_err());
        Ok(())
    }
}
