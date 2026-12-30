use super::{archives::*, *};
const SIGN: &str = "/usr/bin/codesign";
pub fn macho(b: &[u8], types: &[usize]) -> Result<()> {
    require(
        b.len() >= 32
            && u32le(b, 0)? == 0xfeedfacf
            && u32le(b, 4)? == 0x0100000c
            && types.contains(&u32le(b, 12)?),
        "expected arm64 Mach-O",
    )
}
fn diagnostic(tool: &str, args: &[&str]) -> Result<String> {
    let result = Command::new(tool).args(args).output()?;
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    require(result.status.success(), &msg)?;
    Ok(msg)
}
pub fn signed(app: &Path, id: Option<&str>, notary: bool) -> Result<()> {
    let path = text(app)?;
    run_tool(SIGN, &["--verify", "--deep", "--strict", path])?;
    let sig = diagnostic(SIGN, &["-dvv", path])?;
    require(
        sig.lines()
            .any(|l| l.starts_with("Authority=Developer ID Application:"))
            && sig.lines().any(|l| l == "TeamIdentifier=4MEB7MUTAV")
            && sig.contains("(runtime)"),
        "wrong signer or runtime",
    )?;
    if let Some(id) = id {
        require(
            sig.lines().any(|l| l == format!("Identifier={id}"))
                && sig
                    .lines()
                    .any(|l| l == "Authority=Developer ID Application: Steve Clarke (4MEB7MUTAV)"),
            "unexpected Developer ID",
        )?
    }
    if notary {
        run_tool("/usr/bin/xcrun", &["stapler", "validate", path])?;
        let gate = diagnostic(
            "/usr/sbin/spctl",
            &["--assess", "--type", "execute", "--verbose=4", path],
        )?;
        require(
            gate.contains("accepted") && gate.contains("source=Notarized Developer ID"),
            "Gatekeeper did not confirm notarisation",
        )?
    }
    Ok(())
}
fn walk(
    root: &Path,
    path: &Path,
    files: &mut BTreeSet<String>,
    dirs: &mut BTreeSet<String>,
) -> Result<()> {
    for entry in fs::read_dir(path)? {
        let e = entry?;
        let p = e.path();
        let key = text(p.strip_prefix(root)?)?.to_owned();
        if e.file_type()?.is_dir() {
            dirs.insert(key);
            walk(root, &p, files, dirs)?;
        } else {
            files.insert(key);
        }
    }
    Ok(())
}
pub fn extract(zip: &Path, m: &Members, root: &Path) -> Result<()> {
    run_tool("/usr/bin/ditto", &["-x", "-k", text(zip)?, text(root)?])?;
    let mut files = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    walk(root, root, &mut files, &mut dirs)?;
    let mut expected = BTreeSet::new();
    for (name, entry) in m {
        if name.starts_with("__MACOSX/")
            || name.rsplit('/').next().is_some_and(|s| s.starts_with("._"))
        {
            continue;
        }
        let item = Path::new(name);
        for dir in item
            .ancestors()
            .skip(usize::from(entry.kind != "directory"))
        {
            let dir = text(dir)?.trim_end_matches('/');
            if !dir.is_empty() {
                expected.insert(dir.to_owned());
            }
        }
        if entry.kind == "directory" {
            continue;
        }
        require(files.remove(name), "extracted path missing")?;
        let p = root.join(item);
        let meta = p.symlink_metadata()?;
        let data = if entry.kind == "symlink" {
            require(
                meta.is_symlink()
                    && p.canonicalize()?
                        .starts_with(root.join("Meridian Preview 12/Meridian Hull Studio.app")),
                "unexpected link target",
            )?;
            fs::read_link(p)?.as_os_str().as_encoded_bytes().to_vec()
        } else {
            read(&p, entry.bytes.len())?
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            require(
                entry.mode == 0 || meta.permissions().mode() & 0o7777 == entry.mode as u32 & 0o7777,
                "extracted permissions differ",
            )?;
        }
        require(data == entry.bytes, "extracted file changed")?;
    }
    require(
        files.is_empty() && dirs == expected,
        "extracted inventory mismatch",
    )
}
#[cfg(unix)]
fn probe(app: &Path, sha: &str, tag: &str) -> Result<()> {
    use wait_timeout::ChildExt;
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let bundle = root
        .join(app.file_name().ok_or("app name")?)
        .join("Contents");
    let native = bundle.join("MacOS");
    fs::create_dir_all(&native)?;
    let launcher = native.join("LaunchMeridian");
    let game = native.join("meridian-desktop");
    let home = root.join("profile");
    let cwd = root.join("working");
    fs::create_dir(&home)?;
    fs::create_dir(&cwd)?;
    fs::copy(app.join("Contents/Info.plist"), bundle.join("Info.plist"))?;
    fs::copy(app.join("Contents/MacOS/LaunchMeridian"), &launcher)?;
    run_tool(SIGN, &["--remove-signature", text(&launcher)?])?;
    run_tool(SIGN, &["--force", "--sign", "-", text(&launcher)?])?;
    let stub = root.join("probe.c");
    fs::write(
        &stub,
        "#include <stdio.h>\nint main(int n,char**v){for(int i=1;i<n;i++){fputs(v[i],stdout);fputc(0,stdout);}return 0;}\n",
    )?;
    run_tool(
        "/usr/bin/clang",
        &["-arch", "arm64", text(&stub)?, "-o", text(&game)?],
    )?;
    let policy = format!(
        r#"(version 1) (allow default)
 (deny file-write*) (deny network*) (deny process-fork)
 (deny file-read* (subpath "/Users") (subpath "/Volumes") (subpath "/private/tmp") (subpath "/private/var/folders"))
 (allow file-read* (subpath {})) (deny process-exec)
 (allow process-exec (literal {}) (literal {}))"#,
        json!(root),
        json!(launcher),
        json!(game)
    );
    let mut child = Command::new("/usr/bin/sandbox-exec")
        .args(["-p", &policy, text(&launcher)?])
        .current_dir(&cwd)
        .env_clear()
        .env("HOME", &home)
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    if child
        .wait_timeout(std::time::Duration::from_secs(10))?
        .is_none()
    {
        child.kill()?;
        child.wait()?;
        return Err("sandbox probe timed out".into());
    }
    let out = child.wait_with_output()?;
    require(out.status.success(), "isolated launcher failed")?;
    let folder = if tag.contains("-preview.") {
        "Meridian Preview"
    } else {
        "Meridian Stable"
    };
    let save = home
        .join("Library/Application Support")
        .join(folder)
        .join(format!("{tag}-{sha}"))
        .join("saves");
    require(
        out.stdout == format!("--save-dir\0{}\0", text(&save)?).as_bytes(),
        "launcher profile mismatch",
    )
}
#[cfg(not(unix))]
fn probe(_: &Path, _: &str, _: &str) -> Result<()> {
    Err("publish from macOS".into())
}
pub fn verify(zip: &Path, raw: &[u8], pins: &notices::Pins, tag: &str) -> Result<()> {
    let m = decode(raw, false, false)?;
    let mut apps = BTreeSet::new();
    for key in m.keys().filter(|s| !s.starts_with("__MACOSX/")) {
        for dir in Path::new(key).ancestors() {
            if dir
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("app"))
            {
                apps.insert(text(dir)?.trim_end_matches('/'));
            }
        }
    }
    require(apps.len() == 1, "expected one app")?;
    let name = apps.first().ok_or("missing app")?;
    pins.mac(&m, name)?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    extract(zip, &m, &root)?;
    let app = root.join(name);
    signed(&app, None, true)?;
    let contents = app.join("Contents");
    let plist = plist::Value::from_file(contents.join("Info.plist"))?;
    require(
        plist
            .as_dictionary()
            .and_then(|d| d.get("CFBundleExecutable"))
            .and_then(plist::Value::as_string)
            == Some("LaunchMeridian"),
        "wrong launcher",
    )?;
    let mut digests = BTreeSet::new();
    for n in ["LaunchMeridian", "meridian-desktop"] {
        let p = contents.join("MacOS").join(n);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            require(
                p.metadata()?.permissions().mode() & 0o111 != 0,
                "not executable",
            )?;
        }
        require(
            digests.insert(sha(&read(&p, 512 << 20)?)),
            "duplicate executable",
        )?;
        let arch = run_tool("/usr/bin/lipo", &["-archs", text(&p)?])?;
        require(
            arch.split_whitespace().any(|s| s == "arm64"),
            "arm64 missing",
        )?;
        let thin = if arch == "arm64" {
            p
        } else {
            let thin = root.join(format!("thin-{n}"));
            run_tool(
                "/usr/bin/lipo",
                &[text(&p)?, "-thin", "arm64", "-output", text(&thin)?],
            )?;
            thin
        };
        macho(&read(&thin, 512 << 20)?, &[2])?;
    }
    probe(&app, &pins.source, tag)
}
