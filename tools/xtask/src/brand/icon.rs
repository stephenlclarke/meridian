//! Only unsigned Meridian bundles can be changed. Preserve binary plist UIDs.
use super::*;
use crate::fleet::prepare::replace;
use plist::Value as Plist;
use std::io::{Cursor, Write};
const ICON: &str = "meridian.icns";

#[cfg(unix)]
fn icon_mode(plist_mode: u32, same_owner: bool, same_group: bool) -> Result<u32> {
    let readers = plist_mode & 0o044;
    // A group change can either grant or deny access when the two
    // read bits differ. Never publish a resource to a different owner.
    if !same_owner || (!same_group && matches!(readers, 0o040 | 0o004)) {
        return Err("cannot preserve bundle readers".into());
    }
    Ok(0o600 | readers)
}

pub(crate) fn install(app: &Path) -> Result<()> {
    stage(app, replace)
}
fn stage(app: &Path, write: impl Fn(&Path, &[u8]) -> Result<()>) -> Result<()> {
    if app.extension().is_none_or(|s| s != "app") || app.is_symlink() || !app.is_dir() {
        return Err("expected a Meridian app bundle directory".into());
    }
    let dir = app.canonicalize()?.join("Contents");
    let resources = dir.join("Resources");
    let icon = resources.join(ICON);
    let plist = dir.join("Info.plist");
    let bins = dir.join("MacOS");
    let signature = dir.join("_CodeSignature");
    if signature.is_symlink() || signature.try_exists()? {
        return Err("install the icon before signing".into());
    }
    if [&dir, &resources, &icon, &plist, &bins]
        .iter()
        .any(|p| p.is_symlink())
    {
        return Err("expected resources inside the bundle".into());
    }
    let bytes = fs::read(&plist)?;
    let mut info = Plist::from_reader(Cursor::new(&bytes))?;
    let fields = info
        .as_dictionary_mut()
        .ok_or("expected a bundle plist dictionary")?;
    let text = |key: &str| fields.get(key).and_then(Plist::as_string);
    let exe = text("CFBundleExecutable").unwrap_or_default();
    if text("CFBundlePackageType") != Some("APPL")
        || !matches!(exe, "meridian-desktop" | "LaunchMeridian" | "LaunchMedusa")
    {
        return Err("expected a Meridian desktop app executable".into());
    }
    let valid = |name: &str| bins.join(name).is_file() && !bins.join(name).is_symlink();
    if !valid(exe) {
        return Err("bundle executable is missing".into());
    }
    if exe != "meridian-desktop" && !valid("Meridian") {
        return Err("game executable is missing behind its launcher".into());
    }
    fields.insert("CFBundleIconFile".into(), ICON.into());
    let mut data = Vec::new();
    if bytes.starts_with(b"bplist00") {
        info.to_writer_binary(&mut data)?
    } else {
        info.to_writer_xml(&mut data)?
    }
    let manifest: Value =
        serde_json::from_slice(&fs::read(root().join("assets/branding/manifest.json"))?)?;
    let pin = &manifest["outputs"][ICON];
    let payload = fs::read(root().join(string(&pin["path"])?))?;
    verify(&payload, pin, ICON)?;
    fs::create_dir_all(&resources)?;
    if resources.canonicalize()? != resources || (icon.try_exists()? && !icon.is_file()) {
        return Err("invalid app icon destination".into());
    }
    // Stage both resources in Contents. A Resources directory can have a
    // different group, even when its permission bits match those of Contents.
    let mut staged = tempfile::NamedTempFile::new_in(&dir)?;
    staged.write_all(&payload)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let metadata = fs::metadata(&plist)?;
        let new = staged.as_file().metadata()?;
        let mode = icon_mode(
            metadata.mode(),
            new.uid() == metadata.uid(),
            new.gid() == metadata.gid(),
        )?;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
    }
    staged.as_file().sync_all()?;
    staged.persist(icon)?;
    write(&plist, &data)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bundle(exe: &str, binary: bool) -> Result<(tempfile::TempDir, PathBuf, PathBuf, Plist)> {
        let tmp = tempfile::tempdir()?;
        let app = tmp.path().join("Medusa.app");
        let dir = app.join("Contents");
        fs::create_dir_all(dir.join("MacOS"))?;
        fs::write(dir.join("MacOS").join(exe), "entry")?;
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleExecutable".into(), exe.into());
        info.insert("CFBundlePackageType".into(), "APPL".into());
        let path = dir.join("Info.plist");
        if binary {
            info.insert("BuildMetadata".into(), Plist::Uid(plist::Uid::new(7)));
            Plist::from(info.clone()).to_file_binary(path)?;
        } else {
            Plist::from(info.clone()).to_file_xml(path)?;
        }
        Ok((tmp, app, dir, info.into()))
    }
    #[test]
    fn direct_and_launcher_icons_preserve_metadata() -> Result<()> {
        for exe in ["meridian-desktop", "LaunchMedusa", "LaunchMeridian"] {
            for binary in [true, false] {
                let (_tmp, app, dir, mut info) = bundle(exe, binary)?;
                if exe != "meridian-desktop" {
                    assert!(install(&app).is_err());
                    fs::write(dir.join("MacOS/Meridian"), "game")?;
                }
                install(&app)?;
                info.as_dictionary_mut()
                    .ok_or("bundle")?
                    .insert("CFBundleIconFile".into(), ICON.into());
                let path = dir.join("Info.plist");
                assert_eq!(info, Plist::from_file(&path)?);
                assert_eq!(binary, fs::read(path)?.starts_with(b"bplist00"));
                assert_eq!(
                    fs::read(dir.join("Resources").join(ICON))?,
                    fs::read(root().join("crates/meridian-desktop/assets/branding/meridian.icns"))?
                );
            }
        }
        Ok(())
    }
    #[cfg(unix)]
    #[test]
    fn changed_group_cannot_invert_the_reader_policy() -> Result<()> {
        for mode in [0o640, 0o604] {
            assert!(icon_mode(mode, true, false).is_err());
            assert_eq!(icon_mode(mode, true, true)?, mode);
        }
        assert!(icon_mode(0o600, false, true).is_err());
        assert_eq!(icon_mode(0o600, true, false)?, 0o600);
        assert_eq!(icon_mode(0o7777, true, false)?, 0o644);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn icon_limits_access_to_bundle_readers_even_on_replacement() -> Result<()> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let (_tmp, app, dir, _) = bundle("meridian-desktop", false)?;
        let path = dir.join("Resources").join(ICON);
        for mode in [0o640, 0o604, 0o600] {
            fs::set_permissions(dir.join("Info.plist"), fs::Permissions::from_mode(mode))?;
            install(&app)?;
            let icon = fs::metadata(&path)?;
            assert_eq!(icon.mode() & 0o7777, mode);
            assert_eq!(icon.gid(), fs::metadata(dir.join("Info.plist"))?.gid());
        }
        Ok(())
    }

    #[test]
    fn refused_or_interrupted_bundle_preserves_plist() -> Result<()> {
        let (_tmp, app, dir, _) = bundle("meridian-desktop", false)?;
        let path = dir.join("Info.plist");
        let before = fs::read(&path)?;
        fs::create_dir(dir.join("_CodeSignature"))?;
        assert!(install(&app).is_err());
        assert!(!dir.join("Resources").exists());
        assert_eq!(before, fs::read(&path)?);
        fs::remove_dir(dir.join("_CodeSignature"))?;
        #[cfg(unix)]
        {
            let target = app.join("outside");
            fs::create_dir(&target)?;
            std::os::unix::fs::symlink(&target, dir.join("Resources"))?;
            assert!(install(&app).is_err());
            assert_eq!(fs::read_dir(target)?.count(), 0);
            fs::remove_file(dir.join("Resources"))?;
        }
        assert!(
            stage(&app, |p, v| if p.ends_with("Info.plist") {
                Err("failed replacement".into())
            } else {
                replace(p, v)
            })
            .is_err()
        );
        assert_eq!(before, fs::read(&path)?);
        let icon = dir.join("Resources").join(ICON);
        fs::remove_file(&icon)?;
        fs::create_dir(&icon)?;
        assert!(install(&app).is_err());
        assert_eq!(before, fs::read(&path)?);
        fs::remove_dir(icon)?;
        install(&app)?;
        fs::remove_file(dir.join("MacOS/meridian-desktop"))?;
        assert!(install(&app).is_err());
        Plist::Array(Vec::new()).to_file_xml(path)?;
        assert!(install(&app).is_err());
        let (_tmp, app, _, _) = bundle("Unrelated", false)?;
        assert!(install(&app).is_err());
        assert!(install(&app.with_extension("zip")).is_err());
        Ok(())
    }
}
