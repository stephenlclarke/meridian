//! Lock each directory against replacement while publishing the staged file.
use super::*;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Component, Prefix};
fn ordinary(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    !s.ends_with([' ', '.'])
        && !s
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p)
                .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
        })
}
fn pin(path: &Path, directory: bool) -> Result<fs::File> {
    // FILE_SHARE_READ | FILE_SHARE_WRITE, never FILE_SHARE_DELETE.
    // Open the reparse point itself and refuse it before descending further.
    let f = fs::OpenOptions::new()
        .access_mode(0x80)
        .share_mode(3)
        .custom_flags(0x02200000)
        .open(path)?;
    let meta = f.metadata()?;
    if meta.file_attributes() & 0x400 != 0 || meta.is_dir() != directory {
        return Err("unexpected export type or reparse point".into());
    }
    Ok(f)
}
fn existing(path: &Path, name: &std::ffi::OsStr) -> Result<PathBuf> {
    let actual = path.file_name().ok_or("missing file")?;
    if !std::path::Path::new(actual)
        .as_os_str()
        .eq_ignore_ascii_case(name)
        && actual.to_str().ok_or("non-Unicode name")?.to_uppercase()
            != name.to_str().ok_or("non-Unicode name")?.to_uppercase()
    {
        return Err("use the full existing export name".into());
    }
    Ok(PathBuf::from(actual))
}
pub(super) fn export(target: &Path, bytes: &[u8]) -> Result<()> {
    if target
        .components()
        .any(|part| matches!(part, Component::ParentDir))
        || (!target.is_absolute()
            && (target.has_root()
                || matches!(target.components().next(), Some(Component::Prefix(_)))))
    {
        return Err("expected relative path or full drive path".into());
    }
    let name = target.file_name().ok_or("missing file")?;
    let path = std::env::current_dir()?.join(target);
    let mut dir = PathBuf::new();
    let mut handles = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(p)
                if matches!(
                    p.kind(),
                    Prefix::Disk(_) | Prefix::UNC(..) | Prefix::VerbatimDisk(_)
                ) => {}
            Component::RootDir | Component::CurDir => {}
            Component::Normal(s) if ordinary(s.to_str().ok_or("invalid path")?) => {}
            _ => return Err("unexpected Windows path".into()),
        }
    }
    for parent in path
        .ancestors()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        handles.push(pin(parent, true)?);
        dir = parent.to_owned();
    }
    let old = match path.symlink_metadata() {
        Ok(_) => {
            let handle = pin(&path, false)?;
            let dest = dir.join(existing(&path.canonicalize()?, name)?);
            Some((handle, dest))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(bytes)?;
    file.as_file_mut().sync_all()?;
    if let Some((handle, dest)) = old {
        drop(handle);
        file.persist(dest)?;
    } else {
        file.persist_noclobber(path)?;
    }
    drop(handles);
    Ok(())
}
#[test]
fn windows_export_names() -> Result<()> {
    for name in [
        "NUL.json",
        "ship.json:stream",
        "ambiguous.",
        "ambiguous ",
        "COM¹.txt",
        "AUX",
    ] {
        assert!(!ordinary(name));
    }
    for path in [r"\selected\ship.json", r"C:selected\ship.json"] {
        assert!(export(Path::new(path), b"x").is_err());
    }
    assert!(existing(Path::new("other.obj"), "chosen.obj".as_ref()).is_err());
    assert!(existing(Path::new("long-file-name.json"), "LONG-F~1.JSO".as_ref()).is_err());
    let temp = tempdir()?;
    let target = temp.path().join("Ship.json");
    let alternate = temp.path().join("SHIP.json");
    fs::write(&target, b"old")?;
    if alternate.is_file() {
        export(&alternate, b"new")?;
        assert_eq!(fs::read(target)?, b"new");
        assert_eq!(fs::read_dir(temp.path())?.count(), 1);
    }
    Ok(())
}
