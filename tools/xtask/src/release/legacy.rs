//! Frozen distribution audit. Only the originally approved bytes qualify.
use super::{archives::*, *};
pub const TAG: &str = "v0.12.0-preview.1";
pub const SOURCE: &str = "83ceae733d6e4f9cffc81c517fabb3eb7b39fba8";
pub const APPROVAL: &str = "PREVIEW12-APPROVED-INVENTORY.json";
pub const DIGEST: &str = "1833338ebbc60b3aafd2b06f4448be6b29b913962e72016d7efe5d515f68254b";
const ROOT: &str = "Meridian Preview 12/";
const FLEET: &str = "Meridian Fleet Preview.app";
const MEDUSA: &str = "Meridian Medusa Preview.app";
const STUDIO: &str = "Meridian Hull Studio.app";
const SHOW: &str = "Meridian Hull Studio.app/Contents/Helpers/Meridian Hull Showroom.app";
fn rows(m: &Members, list: &Value) -> Result<()> {
    let mut seen = BTreeSet::new();
    for row in array(list)? {
        let key = string(&row["path"])?;
        let e = m.get(key).ok_or("approved member missing")?;
        let hash = if e.kind == "directory" {
            Value::Null
        } else {
            json!(sha(&e.bytes))
        };
        require(
            seen.insert(key)
                && row["size"] == e.bytes.len()
                && row["mode"] == e.mode
                && row["kind"] == e.kind
                && row["sha256"] == hash,
            &format!("unapproved member {key}"),
        )?;
    }
    require(seen.len() == m.len(), "extra archive member")
}
fn runtime(m: &Members, platform: &str, compiled: &str, pins: &notices::Pins) -> Result<()> {
    let r = inventory(m, &format!("{ROOT}STUDIO-RUNTIME-MANIFEST.json"))?;
    let win = platform == "windows";
    let studio = if win { "Meridian Hull Studio" } else { STUDIO };
    let target = if win {
        "x86_64-pc-windows-msvc"
    } else {
        "aarch64-apple-darwin"
    };
    require(
        r["protectedSource"] == SOURCE
            && r["sourceTree"] == pins.tree
            && r["compiledSource"] == compiled
            && r["platform"] == platform
            && r["studioRoot"] == studio
            && r["schema"] == 1
            && r["target"] == target
            && !array(&r["runtimeFiles"])?.is_empty(),
        "invalid Studio identity",
    )?;
    let mut paths = BTreeSet::new();
    for row in array(&r["runtimeFiles"])? {
        let path = string(&row["path"])?;
        require(
            paths.insert(path) && (path == studio || path.starts_with(&format!("{studio}/"))),
            "unexpected Studio path",
        )?;
        let dir = row["kind"] == "directory";
        let name = format!(
            "{ROOT}{}{}",
            path.trim_end_matches('/'),
            if dir { "/" } else { "" }
        );
        let Some(entry) = m.get(&name) else {
            require(
                dir && row["bytes"] == 0
                    && row["sha256"].is_null()
                    && m.keys().any(|s| s.starts_with(&name)),
                "missing runtime member",
            )?;
            continue;
        };
        let b = &entry.bytes;
        require(
            row["kind"] == entry.kind
                && row["bytes"] == b.len()
                && entry.mode & 0o7777 == index(&row["mode"])? & 0o7777
                && (dir || row["sha256"] == sha(b)),
            "Studio runtime manifest differs",
        )?;
        if entry.kind == "symlink" {
            require(row["target"] == std::str::from_utf8(b)?, "changed symlink")?;
        }
        if win && (name.ends_with(".dll") || name.ends_with(".pyd")) {
            windows::pe(b, false)?;
            require(
                !array(&row["noticePaths"])?.is_empty()
                    && row["componentId"].is_string()
                    && !row["sourceArtifact"].is_null(),
                "missing runtime provenance",
            )?;
            for n in array(&row["noticePaths"])? {
                file(m, &format!("{ROOT}{}", string(n)?))?;
            }
        } else if !win
            && entry.kind == "file"
            && (b.starts_with(&[207, 250, 237, 254])
                || name.ends_with(".so")
                || name.ends_with(".dylib"))
        {
            mac::macho(b, &[2, 6, 8]).map_err(|e| format!("{path}: {e}"))?
        }
    }
    Ok(())
}
fn windows_layout(m: &Members, compiled: &str, tree: &str) -> Result<()> {
    let id = inventory(m, &format!("{ROOT}SOURCE-IDENTITY.json"))?;
    require(
        id["protectedMain"] == SOURCE && id["gitTree"] == tree && id["compiledSource"] == compiled,
        "wrong Windows identity",
    )?;
    for (key, profile) in [
        ("profileDirectory", "saves-preview12-83ceae73"),
        ("medusaProfileDirectory", "saves-medusa-preview"),
    ] {
        let prefix = format!("{ROOT}{profile}/");
        require(
            id[key] == profile
                && m.keys().filter(|k| k.starts_with(&prefix)).count() == 1
                && m.contains_key(&prefix),
            "nonempty Windows save directory",
        )?;
    }
    for launcher in [
        "Launch Meridian.cmd",
        "Launch Medusa Preview.cmd",
        "Launch Hull Studio.cmd",
    ] {
        file(m, &format!("{ROOT}{launcher}"))?;
    }
    let mut count = 0;
    for (name, e) in m {
        if name.ends_with(".exe") {
            windows::pe(&e.bytes, false)?;
            count += 1;
        }
    }
    require(
        count == 4
            && file(m, &format!("{ROOT}bin/meridian-desktop.exe"))?
                == file(
                    m,
                    &format!("{ROOT}Meridian Hull Studio/_internal/meridian-desktop.exe"),
                )?,
        "Studio executable mismatch",
    )
}
fn mac_layout(m: &Members, archive: &Path, compiled: &str, tree: &str, online: bool) -> Result<()> {
    let id = inventory(m, &format!("{ROOT}BUILD-IDENTITY.json"))?;
    require(
        id["protectedReleaseSource"] == SOURCE
            && id["protectedSourceTree"] == tree
            && id["compiledSource"] == compiled
            && id["version"] == "0.12.0"
            && id["build"] == 12,
        "wrong Mac identity",
    )?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    mac::extract(archive, m, &root)?;
    let short = &compiled[..8];
    let mut seen = BTreeSet::new();
    for (name, suffix, exe) in [
        (FLEET, format!("preview12.{short}"), "LaunchMeridian"),
        (MEDUSA, format!("medusa-preview.{short}"), "LaunchMedusa"),
        (STUDIO, "hullstudio".into(), "Meridian Hull Studio"),
        (SHOW, "hullstudio.showroom".into(), "meridian-desktop"),
    ] {
        let ident = format!("io.xyzzy.meridian.{suffix}");
        let app = root.join(ROOT).join(name);
        let plist = plist::Value::from_file(app.join("Contents/Info.plist"))?;
        let field = |k: &str| {
            plist
                .as_dictionary()
                .and_then(|d| d.get(k))
                .and_then(plist::Value::as_string)
                .unwrap_or_default()
        };
        require(
            field("CFBundleIdentifier") == ident
                && field("CFBundlePackageType") == "APPL"
                && field("CFBundleExecutable") == exe,
            "bundle identity differs",
        )?;
        mac::macho(
            file(m, &format!("{ROOT}{name}/Contents/MacOS/{exe}"))?,
            &[2],
        )?;
        mac::signed(&app, Some(&ident), online && name != SHOW)?;
        if name != SHOW {
            let a = &id["apps"][name];
            require(
                a["bundleIdentifier"] == ident
                    && a["appleNotaryStatus"] == "Accepted"
                    && seen.insert(string(&a["appleNotarySubmissionID"])?),
                "invalid notary submission",
            )?;
        }
        if name == FLEET || name == MEDUSA {
            let ns = if name == FLEET {
                "saves"
            } else {
                "medusa-preview"
            };
            require(
                field("MeridianSourceRevision") == SOURCE
                    && field("MeridianSourceTree") == tree
                    && field("MeridianCompiledRevision") == compiled
                    && field("MeridianSaveNamespace") == format!("{ROOT}{ns}-v17-{short}"),
                "incorrect save namespace",
            )?;
            mac::macho(
                file(m, &format!("{ROOT}{name}/Contents/MacOS/Meridian"))?,
                &[2],
            )?;
        }
    }
    mac::macho(
        file(
            m,
            &format!("{ROOT}{STUDIO}/Contents/Frameworks/meridian-hull-tool"),
        )?,
        &[2],
    )
}
pub fn audit(path: &Path, online: bool) -> Result<()> {
    let raw = read(&path.join(APPROVAL), LIMIT)?;
    require(sha(&raw) == DIGEST, "altered approval inventory")?;
    let a = parse(&raw)?;
    let pins = notices::Pins::load(SOURCE, false)?;
    require(
        a["source"] == SOURCE && a["tree"] == pins.tree && a["schema"] == 1,
        "wrong approval source",
    )?;
    for (platform, zip) in ["macos", "windows"].into_iter().zip(ZIPS) {
        let entry = &a["platforms"][platform];
        let compiled = commit(string(&entry["compiledSource"])?)?;
        let archive = path.join(zip);
        let bytes = read(&archive, 2 << 30)?;
        require(
            entry["archiveSha256"] == sha(&bytes),
            "archive changed after approval",
        )?;
        let win = platform == "windows";
        let m = decode(&bytes, win, true)?;
        rows(&m, &entry["members"])?;
        runtime(&m, platform, compiled, &pins)?;
        if win {
            pins.verify(&m, ROOT, &["notices/"], true)?;
            windows_layout(&m, compiled, &pins.tree)?;
        } else {
            let prefix = [FLEET, MEDUSA, SHOW].map(|n| format!("{n}/Contents/Resources/Notices/"));
            pins.verify(&m, ROOT, &prefix.each_ref().map(String::as_str), true)?;
            mac_layout(&m, &archive, compiled, &pins.tree, online)?;
        }
        println!("Verified {platform} {} frozen members", m.len());
    }
    Ok(())
}
