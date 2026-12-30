use super::{checks::*, publish::*, *};
use std::cell::RefCell;
const SOURCE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TAG: &str = "v1.1.0";
#[derive(Default)]
struct Host {
    draft: bool,
    exists: bool,
    tagged: bool,
    downloads: usize,
    edits: usize,
    branches: usize,
    issue: String,
}
thread_local! {static HOST:RefCell<Host>=RefCell::default();}
fn jobs(names: &[&str]) -> Value {
    json!({"jobs":names.iter().map(|n|json!({"name":n,"conclusion":"success"})).collect::<Vec<_>>()})
}
fn workflow(branch: &str, id: usize) -> Value {
    json!({"head_branch":branch,"id":id,"run_attempt":1,"status":"completed","conclusion":"success","event":"push","head_sha":SOURCE,"created_at":"2025-01-01","path":".github/workflows/release.yml"})
}
fn asset(name: &str, id: usize) -> Value {
    json!({"name":name,"id":id,"state":"uploaded","digest":format!("sha256:{}",sha(name.as_bytes()))})
}
fn release(h: &Host) -> Value {
    let mut v = json!({"tag_name":TAG,"prerelease":false,"draft":h.draft,"body":"notes","html_url":"local","assets":[asset(ZIPS[0],1),asset(ZIPS[1],2)]});
    match h.issue.as_str() {
        "asset" => v["assets"][0]["digest"] = "wrong".into(),
        "metadata" => v["body"] = "stale".into(),
        "duplicate" => v["assets"][1] = v["assets"][0].clone(),
        "missing" => v["assets"] = json!([]),
        "ambiguous" => v["assets"][1] = json!({"id":1,"state":"starter","size":0,"name":ZIPS[1]}),
        "starter" => v["assets"][1] = json!({"id":2,"state":"starter","size":0,"name":ZIPS[1]}),
        _ => {}
    }
    v
}
pub fn mock(args: &[&str]) -> Result<String> {
    HOST.with_borrow_mut(|h|->Result<String>{
 let path=args.last().ok_or("empty command")?.strip_prefix("repos/stephenlclarke/meridian/").unwrap_or("");
 let out=match args{
 ["release","create",TAG,rest @ ..]=>{assert!(rest.contains(&"--draft")&&h.tagged&&!h.exists);h.exists=true;h.draft=true;Value::Null},
 ["release","edit",TAG,rest @ ..]=>{assert!(rest.contains(&"--latest=true")&&h.draft&&h.downloads==1);h.edits+=1;h.draft=false;Value::Null},
 ["release","upload",TAG,..]=>{assert!(h.draft);h.issue.clear();Value::Null},
 ["release","download",TAG,"--repo",REPO,"--dir",dir]=>{h.downloads+=1;for name in ZIPS{fs::write(Path::new(dir).join(name),if h.issue=="download"{"wrong"}else{name})?;}Value::Null},
 ["api","--method","DELETE",url] if url.ends_with("assets/2")&&h.issue=="starter"=>Value::Null,
 ["api","--paginate","--slurp",_]=>if h.exists{json!([[release(h)]])}else{json!([[]])},
 ["api",url,..] if url.ends_with("/git/tags")=>json!({"sha":SOURCE}),
 ["api",url,..] if url.ends_with("/git/refs")=>{h.tagged=true;Value::Null},
 _ if path.starts_with("git/matching-refs/")=>if h.tagged{json!([{"ref":format!("refs/tags/{TAG}"),"object":{"type":"tag","sha":SOURCE}}])}else{json!([])},
 _ if path.starts_with("git/tags/")=>json!({"tag":TAG,"object":{"type":"commit","sha":if h.issue=="tag"&&h.downloads>0{"moved"}else{SOURCE}}}),
 _ if path.starts_with("releases/tags/")=>release(h),
 _ if path.starts_with("compare/")=>json!({"status":"identical"}),
 _ if path=="branches/stable"=>{h.branches+=1;json!({"commit":{"sha":if h.issue=="branch"&&h.branches==3{"moved"}else{SOURCE}}})},
 _ if path.starts_with("actions/workflows/ci.yml/")=>json!({"workflow_runs":[workflow("main",1)]}),
 _ if path.starts_with("actions/workflows/release.yml/")=>json!({"workflow_runs":[workflow("stable",2)]}),
 _ if path.starts_with("actions/runs/1/attempts/")=>if h.issue=="sonar"&&h.downloads>0{jobs(&MAIN[..3])}else{jobs(MAIN)},
 _ if path.starts_with("actions/runs/2/attempts/")=>jobs(RELEASE),
 _ if path=="actions/runs/2/artifacts?per_page=100"=>json!({"artifacts":[{"id":9,"name":"release-platform-coverage-1","expired":h.issue=="expired"}]}),
 _=>return Err(format!("unexpected host operation {args:?}").into())};
 Ok(out.to_string())
 })
}
#[test]
fn stable_publication_recovery_and_every_boundary_fail_closed() -> Result<()> {
    for (issue, ok) in [
        ("", true),
        ("starter", true),
        ("missing", true),
        ("recover", true),
        ("metadata", false),
        ("asset", false),
        ("branch", false),
        ("duplicate", false),
        ("tag", false),
        ("download", false),
        ("sonar", false),
        ("ambiguous", false),
    ] {
        let d = tempfile::tempdir()?;
        let recovery = issue == "recover";
        HOST.set(Host {
            draft: !recovery,
            exists: !issue.is_empty(),
            tagged: !issue.is_empty(),
            issue: issue.into(),
            ..Host::default()
        });
        let assets = ZIPS.map(|n| (n.to_owned(), sha(n.as_bytes()))).into();
        let result = exercise(TAG, SOURCE, d.path(), assets, "notes".into(), recovery);
        assert_eq!(result.is_ok(), ok, "{issue}: {result:?}");
        assert_eq!(d.path().join("release-receipt.json").exists(), ok);
        HOST.with_borrow(|h| {
            assert_eq!(h.edits, usize::from(ok && !recovery));
            if ok {
                assert_eq!(h.downloads, if recovery { 1 } else { 2 })
            }
        });
    }
    Ok(())
}
#[test]
fn only_direct_other_branch_artifacts_qualify() -> Result<()> {
    HOST.set(Host::default());
    assert_eq!(provider(SOURCE, "preview")?, Some((2, 9)));
    assert_eq!(provider(SOURCE, "stable")?, None);
    HOST.with_borrow_mut(|h| h.issue = "expired".into());
    assert_eq!(provider(SOURCE, "preview")?, None);
    Ok(())
}
#[test]
fn latest_attempt_and_latest_push_are_distinct() -> Result<()> {
    for branch in ["stable", "main"] {
        let mut old = workflow(branch, 1);
        old["run_started_at"] = "2026".into();
        let runs = json!({"workflow_runs":[old,workflow(branch,2),workflow("unrelated",3)]});
        assert_eq!(
            latest(&runs, branch, Some(SOURCE)).ok_or("run")?["id"],
            if branch == "main" { 1 } else { 2 }
        );
        assert!(latest(&runs, branch, Some("other")).is_none());
    }
    Ok(())
}
#[test]
fn partial_attempts_only_inherit_unscheduled_jobs() -> Result<()> {
    let mut r = workflow("main", 1);
    r["run_attempt"] = 2.into();
    for (primary, alt) in [(MAIN, REUSED), (RELEASE, ALT)] {
        for route in [primary, alt] {
            let qualified = qualify(&r, primary, alt, |n| {
                Ok(if n == 2 {
                    jobs(&route[..1])
                } else {
                    jobs(route)
                })
            })?;
            assert_eq!(qualified[route[0]], 2);
            assert_eq!(qualified[route[1]], 1);
            assert!(qualify(&r, primary, alt, |_| Ok(jobs(&route[..1]))).is_err());
        }
        for conclusion in ["failure", "cancelled", "timed_out", "skipped"] {
            let mut page = jobs(primary);
            page["jobs"][0]["conclusion"] = conclusion.into();
            assert!(
                qualify(&r, primary, alt, |n| Ok(if n == 1 {
                    jobs(primary)
                } else {
                    page.clone()
                }))
                .is_err()
            );
        }
        assert!(qualify(&r, primary, alt, |_| Ok(jobs(&[primary[0], primary[0]]))).is_err());
    }
    Ok(())
}
#[test]
fn release_arguments_and_tag_precedence() -> Result<()> {
    for bad in [
        "-x",
        "..",
        "a/b",
        "a".repeat(39).as_str(),
        &SOURCE.to_uppercase(),
    ] {
        assert!(commit(bad).is_err())
    }
    for bad in ["main", "--help", "stable/../"] {
        assert!(channel(bad).is_err())
    }
    assert!(run_tool("echo", &["stuff"]).is_err());
    for bad in [
        "v1.0",
        "vx.y.z",
        "v1.01.0",
        "--version",
        "v0.12.0-preview.1",
    ] {
        assert!(version(bad, false).is_err())
    }
    assert!(bump(Some(TAG), "", "").is_err());
    assert!(bump(None, "", "--version").is_err());
    assert_eq!(bump(None, "", "1.2.3")?, "v1.2.3-preview.1");
    for (msg, new) in [
        ("chore: skip", "1.2.3-preview.5"),
        ("perf(dev): speed", "1.2.4-preview.1"),
        ("fix: foo\0feat(ui): add", "1.3.0-preview.1"),
        ("feat: hi\nBREAKING CHANGE: foo", "2.0.0-preview.1"),
        ("fix(ship)!: replace", "2.0.0-preview.1"),
    ] {
        assert_eq!(bump(Some("v1.2.3-preview.4"), msg, "")?, format!("v{new}"));
    }
    let mut records = vec![];
    for id in 1..=6 {
        records.push(json!({"id":id,"draft":id==5,"prerelease":id!=6,"tag_name":format!("v1.2.3-preview.{id}"),"published_at":"2025"}))
    }
    assert_eq!(
        previews(&records).iter().skip(3).collect::<Vec<_>>(),
        [&"v1.2.3-preview.1"]
    );
    Ok(())
}
#[test]
fn stage_isolated_locked_and_exclusive() -> Result<()> {
    let d = tempfile::tempdir()?;
    let base = d.path();
    let input = base.join("good");
    fs::create_dir(&input)?;
    let lock = base.join("lock");
    let held = open(&lock, true)?;
    assert!(open(&lock, true).is_err());
    held.unlock()?;
    drop(held);
    open(&lock, true)?;
    let out = base.join("out");
    fs::create_dir(&out)?;
    for n in ["../good", "-file", "Good", "a/b", "good"] {
        assert!(stage(base, n, TAG, &out).is_err())
    }
    for name in [
        ZIPS[0],
        ZIPS[1],
        "RELEASE-NOTES.md",
        "windows-build.json",
        "macos-build.json",
    ] {
        fs::write(input.join(name), [0, 10, 13, 255])?
    }
    let receipt = stage(base, "good", TAG, &out)?;
    fs::write(input.join(ZIPS[0]), "changed")?;
    assert_eq!(fs::read(out.join(ZIPS[0]))?, [0, 10, 13, 255]);
    fs::write(receipt, "keep")?;
    assert!(stage(base, "good", TAG, base).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&input, base.join("link"))?;
        assert!(stage(base, "link", TAG, base).is_err())
    }
    let mut assets = ZIPS.map(|n| (n.to_string(), "a".to_string())).into();
    let body = metadata(base, TAG, SOURCE, &mut assets, "--help")?;
    assert!(body.starts_with("--help\n\nVersion"));
    assert_eq!(assets.len(), 4);
    assert_eq!(
        fs::read_to_string(base.join("SHA256SUMS.txt"))?,
        "a  Meridian-macos-arm64.zip\na  Meridian-windows-x64.zip\n"
    );
    assert!(metadata(base, TAG, SOURCE, &mut assets, "changed").is_err());
    Ok(())
}

fn sample(name: &str, data: &[u8], mode: u16) -> Vec<u8> {
    let mut b = vec![];
    for magic in [0x04034b50u32, 0x02014b50] {
        let offset = b.len();
        b.extend(magic.to_le_bytes());
        if offset != 0 {
            b.extend([20, 3]);
        }
        b.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        b.extend(crc32fast::hash(data).to_le_bytes());
        for _ in 0..2 {
            b.extend((data.len() as u32).to_le_bytes());
        }
        b.extend((name.len() as u16).to_le_bytes());
        b.extend([0, 0]);
        if offset != 0 {
            b.extend([0; 8]);
            b.extend(mode.to_le_bytes());
            b.extend([0; 4]);
        }
        b.extend(name.as_bytes());
        if offset == 0 {
            b.extend(data);
        } else {
            let size = b.len() - offset;
            b.extend([80, 75, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
            b.extend((size as u32).to_le_bytes());
            b.extend((offset as u32).to_le_bytes());
            b.extend([0, 0]);
        }
    }
    b
}
#[test]
fn bounded_zip_paths_and_raw_crc() -> Result<()> {
    for win in [false, true] {
        let valid = sample("path/file", b"hello", 0o100644);
        let m = archives::decode(&valid, win, false)?;
        assert_eq!(archives::file(&m, "path/file")?, b"hello");
        for n in 0..valid.len() {
            assert!(archives::decode(&valid[..n], win, false).is_err());
        }
        for pos in [
            0,
            6,
            18,
            22,
            30,
            39,
            44,
            52,
            60,
            64,
            68,
            86,
            90,
            valid.len() - 8,
        ] {
            let mut b = valid.clone();
            b[pos] ^= 1;
            assert!(archives::decode(&b, win, false).is_err(), "{pos}");
        }
        for n in [
            "../x",
            "a/./x",
            "x//a",
            "/file",
            r"a\x",
            "a:b",
            "a\0b",
            "session.lock",
            "SAVE.MERIDIAN",
            "profile.meridian.bak",
            "a/._Session.lock",
            "saves-1/t",
            "a/saves/a",
            "medusa-preview.lock",
            "b.profraw",
            ".save-1-1234567890abcdef.pending",
        ] {
            assert!(
                archives::decode(&sample(n, b"x", 0), win, false).is_err(),
                "{n}"
            )
        }
        for mode in [0o040755, 0o120777, 0o010600] {
            assert!(archives::decode(&sample("x", b"x", mode), win, false).is_err());
        }
    }
    for n in [
        "foo/CON.exe",
        "lpt¹.txt",
        "AUX",
        "NUL.txt",
        "file?",
        "bad. ",
        "a*/b",
    ] {
        assert!(archives::decode(&sample(n, b"x", 0), true, false).is_err())
    }
    for n in ["__MACOSX/unrelated", "._missing"] {
        assert!(archives::decode(&sample(n, b"x", 0), false, false).is_err())
    }
    Ok(())
}
#[test]
fn launcher_is_exact_and_only_saves_in_a_private_directory() -> Result<()> {
    let s = "@echo off\nsetlocal\npushd \"%~dp0\" || exit /b 1\n\"%~dp0bin\\meridian-desktop.exe\" --save-dir \"%~dp0saves-v1-1\"\nset \"MERIDIAN_EXIT=%ERRORLEVEL%\"\npopd\nexit /b %MERIDIAN_EXIT%\n";
    assert_eq!(
        windows::profile(s.replace('\n', "\r\n").as_bytes())?,
        "saves-v1-1"
    );
    for p in ["saves", "saves-x-", "saves-../x", "saves-a b", "saves-7&"] {
        assert!(windows::profile(s.replace("saves-v1-1", p).as_bytes()).is_err())
    }
    assert!(windows::profile(format!("{s}exit").as_bytes()).is_err());
    Ok(())
}
#[test]
fn executable_headers_and_entry_are_verified() -> Result<()> {
    let mut b = vec![0; 1024];
    b[..2].copy_from_slice(b"MZ");
    b[64..68].copy_from_slice(b"PE\0\0");
    for (i, v) in [
        (60, 64u32),
        (68, 0x18664),
        (84, 0x20070),
        (88, 0x20b),
        (104, 4096),
        (120, 4096),
        (124, 512),
        (144, 8192),
        (148, 512),
        (208, 512),
        (212, 4096),
        (216, 512),
        (220, 512),
        (236, 0x20000000),
    ] {
        b[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    windows::pe(&b, true)?;
    for i in [
        0, 60, 64, 68, 84, 88, 104, 120, 124, 144, 148, 208, 212, 216, 220, 236,
    ] {
        let mut bad = b.clone();
        bad[i..i + 4].fill(0);
        assert!(windows::pe(&bad, true).is_err(), "{i}")
    }
    let mut header = [0u8; 32];
    header[..8].copy_from_slice(&[207, 250, 237, 254, 12, 0, 0, 1]);
    header[12] = 2;
    mac::macho(&header, &[2])?;
    for i in [0, 4, 12] {
        let mut bad = header;
        bad[i] ^= 4;
        assert!(mac::macho(&bad, &[2]).is_err())
    }
    Ok(())
}
#[test]
fn duplicate_inventory_keys_and_missing_approval_fail() -> Result<()> {
    assert!(parse(br#"{"files":[{"name":"a","name":"b"}]}"#).is_err());
    let d = tempfile::tempdir()?;
    fs::write(d.path().join(legacy::APPROVAL), "{}")?;
    assert!(legacy::audit(d.path(), false).is_err());
    for id in ["meridian-missions", "meridian-mission-content"] {
        let p = format!("crates/{id}/notices/foo/LICENSE");
        let name = notices::location(&p, true).ok_or("missing path")?;
        assert_eq!(
            name,
            format!("Dependency provenance/{}-LICENSE", &sha(p.as_bytes())[..16])
        );
        assert!(notices::location(&p, false).is_none());
        assert!(notices::location(&format!("crates/{id}/SOURCE.json"), true).is_some());
    }
    Ok(())
}
