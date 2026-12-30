//! Standalone Studio distribution. The editor, validator and optional game
//! are separate executables. All runtime data stays inside the distribution.
use super::*;
const NAME: &str = "Meridian Hull Studio";
const GAME: &str = "Meridian Hull Showroom";
const GAME_BIN: &str = "meridian-desktop";
const VALIDATOR: &str = "meridian-hull-tool";
const NESTED: &str = "Contents/Helpers/Meridian Hull Showroom.app";
static RESOURCES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
pub(super) fn data() -> PathBuf {
    RESOURCES.get().cloned().unwrap_or_else(root)
}
fn program(folder: &Path, exe: &str) -> PathBuf {
    folder.join(format!("{exe}{}", env::consts::EXE_SUFFIX))
}
fn helper(bin: &Path, mac: bool) -> Result<PathBuf> {
    if mac {
        Ok(bin
            .parent()
            .and_then(Path::parent)
            .ok_or("invalid Studio bundle")?
            .join(NESTED)
            .join("Contents/MacOS")
            .join(GAME_BIN))
    } else {
        Ok(program(bin, GAME_BIN))
    }
}
pub(crate) fn launch(args: &[String]) -> Result<bool> {
    let exe = env::current_exe()?;
    if exe.file_stem().is_none_or(|n| n != NAME) {
        return Ok(false);
    }
    let bin = exe.parent().ok_or("missing Studio executable")?;
    let data = if cfg!(target_os = "macos") {
        bin.parent().ok_or("missing Contents")?.join("Resources")
    } else {
        bin.join("Resources")
    };
    RESOURCES.set(data).map_err(|_| "Studio already running")?;
    let validator = program(bin, VALIDATOR);
    let game = helper(bin, cfg!(target_os = "macos"))?;
    let mut options = vec![
        "--validator".to_owned(),
        validator.to_str().ok_or("validator path")?.to_owned(),
    ];
    if game.is_file() {
        options.extend([
            "--game".into(),
            game.to_str().ok_or("game path")?.to_owned(),
        ]);
    }
    options.extend_from_slice(args);
    run(&options)?;
    Ok(true)
}
fn bundle(app: &Path, title: &str, id: &str, exe: &str) -> Result<()> {
    let mut info = plist::Dictionary::new();
    for (key, val) in [
        ("CFBundleIdentifier", id),
        ("CFBundleName", title),
        ("CFBundleDisplayName", title),
        ("CFBundleExecutable", exe),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleVersion", "1"),
        ("CFBundleShortVersionString", "1.0"),
    ] {
        info.insert(key.into(), val.into());
    }
    info.insert("NSHighResolutionCapable".into(), true.into());
    plist::Value::Dictionary(info).to_file_xml(app.join("Contents/Info.plist"))?;
    Ok(())
}
fn signing(identity: Option<&str>) -> Vec<&str> {
    let mut a = vec!["--force", "--sign", identity.unwrap_or("-")];
    if identity.is_some() {
        a.extend(["--options", "runtime", "--timestamp"])
    }
    a
}
fn sign(app: &Path, identity: Option<&str>, child: bool) -> Result<()> {
    let tool = "/usr/bin/codesign";
    let sign = |p: &Path| -> Result<()> {
        if !Command::new(tool)
            .args(signing(identity))
            .arg(p)
            .status()?
            .success()
        {
            return Err("Studio signing failed".into());
        }
        Ok(())
    };
    if child {
        sign(&app.join(NESTED))?;
    }
    sign(&app.join("Contents/MacOS").join(VALIDATOR))?;
    sign(app)?;
    if !Command::new(tool)
        .args(["--verify", "--deep", "--strict"])
        .arg(app)
        .status()?
        .success()
    {
        return Err("Studio signature verification failed".into());
    }
    Ok(())
}
pub(crate) fn create(args: &[String]) -> Result<()> {
    if !cfg!(any(target_os = "macos", windows)) {
        return Err("Studio packaging requires macOS or Windows".into());
    }
    let (mut validator, mut game, mut destination, mut identity) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or("missing Studio package argument")?;
        match flag.as_str() {
            "--validator" => validator = Some(Path::new(value)),
            "--game" => game = Some(Path::new(value)),
            "--dist" => destination = Some(Path::new(value)),
            "--signing-identity" => identity = Some(value.as_str()),
            _ => return Err("unknown Studio package option".into()),
        }
    }
    let validator = validator.ok_or("missing validator")?.canonicalize()?;
    let dest = destination.ok_or("missing destination")?;
    let mac = cfg!(target_os = "macos");
    if !mac && identity.is_some() {
        return Err("signing identity requires macOS".into());
    }
    let reference = definition::example()?;
    let studio = Studio {
        sample: reference.clone(),
        reference,
        validator: validator.clone(),
        game: None,
        running: Arc::default(),
    };
    if !studio.validate(&studio.sample)?.1 {
        return Err("invalid bundled reference".into());
    }
    fs::create_dir_all(dest)?;
    let tmp = tempfile::tempdir_in(dest)?;
    let name = if mac {
        format!("{NAME}.app")
    } else {
        NAME.to_owned()
    };
    let app = tmp.path().join(&name);
    let bin = if mac {
        app.join("Contents/MacOS")
    } else {
        app.clone()
    };
    let resources = if mac {
        app.join("Contents/Resources")
    } else {
        app.join("Resources")
    };
    fs::create_dir_all(&bin)?;
    fs::copy(env::current_exe()?, program(&bin, NAME))?;
    fs::copy(validator, program(&bin, VALIDATOR))?;
    let copy = |name: &str| -> Result<()> {
        let path = resources.join(name);
        fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        fs::copy(root().join(name), path)?;
        Ok(())
    };
    for file in [
        "index.html",
        "style.css",
        "app.js",
        "geometry.js",
        "viewer.js",
    ] {
        copy(&format!("tools/hull_studio/web/{file}"))?;
    }
    for file in [
        "SOURCE-GEOMETRY.json",
        "resource.toml",
        "engineering.json",
        "source.vertices",
        "source-triangles.bin",
        "source-piece-membership.bin",
        "PIECES.json",
        "LICENSE",
    ] {
        copy(&format!("assets/fleet/sh023/{file}"))?;
    }
    copy("integration/sh023-peregrine-mk3/SURFACE-FIT.json")?;
    copy("LICENSE")?;
    if let Some(path) = game {
        copy("assets/fleet/sh171/LICENSE")?;
        let target = helper(&bin, mac)?;
        fs::create_dir_all(target.parent().ok_or("missing game directory")?)?;
        fs::copy(path, target)?;
        if mac {
            let child = app.join(NESTED);
            bundle(
                &child,
                GAME,
                "io.xyzzy.meridian.hullstudio.showroom",
                GAME_BIN,
            )?;
            crate::brand::icon::install(&child)?;
        }
    }
    if mac {
        bundle(&app, NAME, "io.xyzzy.meridian.hullstudio", NAME)?;
        sign(&app, identity, game.is_some())?;
    }
    let target = dest.join(name);
    if target.try_exists()? || target.is_symlink() {
        return Err("Studio destination already exists".into());
    }
    fs::rename(app, target)?;
    println!(
        "Packaged SH023 reference SHA-256 {}",
        fleet::sha(&encode(&studio.sample)?)
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers_and_signatures() -> Result<()> {
        let tmp = tempdir()?;
        let app = tmp.path().join("Studio.app");
        let bin = app.join("Contents/MacOS");
        let game = helper(&bin, true)?;
        let child = app.join(NESTED);
        assert_eq!(game, child.join("Contents/MacOS/meridian-desktop"));
        assert_eq!(helper(&bin, false)?, program(&bin, GAME_BIN));
        fs::create_dir_all(game.parent().ok_or("missing parent")?)?;
        bundle(
            &child,
            GAME,
            "io.xyzzy.meridian.hullstudio.showroom",
            GAME_BIN,
        )?;
        let info = plist::Value::from_file(child.join("Contents/Info.plist"))?;
        let d = info.as_dictionary().ok_or("dictionary")?;
        assert!(!d.contains_key("LSUIElement"));
        assert_eq!(
            d["CFBundleIdentifier"].as_string(),
            Some("io.xyzzy.meridian.hullstudio.showroom")
        );
        assert_eq!(d["CFBundleExecutable"].as_string(), Some(GAME_BIN));
        assert_eq!(signing(None), ["--force", "--sign", "-"]);
        assert_eq!(
            signing(Some("dev")),
            [
                "--force",
                "--sign",
                "dev",
                "--options",
                "runtime",
                "--timestamp"
            ]
        );
        Ok(())
    }
}
