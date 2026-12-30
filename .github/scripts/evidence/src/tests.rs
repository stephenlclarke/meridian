use super::*;
use github::{Route::*, *};
fn checkout() -> Result<tempfile::TempDir> {
    let t = tempfile::Builder::new().prefix("ci&a ").tempdir()?;
    let d = t.path();
    fs::create_dir(d.join("coverage"))?;
    for name in FILES {
        fs::write(report(d, name)?, "measured")?;
    }
    for args in [
        vec!["init", "-q"],
        vec!["commit", "--allow-empty", "-qm", "before"],
        vec!["commit", "--allow-empty", "-qm", "merged"],
    ] {
        assert!(
            Command::new("git")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .current_dir(d)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null"
                ])
                .args(args)
                .status()?
                .success()
        );
    }
    Ok(t)
}
#[test]
fn rebind_and_reject_changed_inputs() -> Result<()> {
    let t = checkout()?;
    let root = t.path();
    let rev = git(root, "HEAD")?;
    let origin = "/old & root";
    let xml = report(root, "branding-sonar.xml")?;
    fs::write(&xml, "<source>/old &amp; root</source>/old &amp; root/file")?;
    let raw = report(root, "lcov.info")?;
    fs::write(&raw, "SF:/old & root/src")?;
    process(root, "record", &rev, 0, "")?;
    process(root, "verify", &rev, 0, "")?;
    assert!(process(root, "verify", &"e".repeat(40), 0, "").is_err());
    let path = report(root, RECEIPT)?;
    let mut data = receipt(root)?;
    for bad in ["/", "relative", "/a/../b"] {
        data["checkout"] = bad.into();
        fs::write(&path, data.to_string())?;
        assert!(process(root, "rebind", &rev, 0, "").is_err());
    }
    data["checkout"] = origin.into();
    fs::write(path, data.to_string())?;
    process(root, "rebind", &rev, 0, "")?;
    let escaped = escape(root.to_str().unwrap(), "test.xml")?;
    assert_eq!(
        fs::read_to_string(xml)?,
        format!("<source>{escaped}</source>{escaped}/file")
    );
    assert_eq!(
        fs::read_to_string(&raw)?,
        format!("SF:{}/src", root.display())
    );
    process(root, "record", &rev, 0, "")?;
    for content in ["altered", ""] {
        fs::write(&raw, content)?;
        assert!(process(root, "verify", &rev, 0, "").is_err());
    }
    fs::remove_file(&raw)?;
    assert!(process(root, "record", &rev, 0, "").is_err());
    assert!(report(root, "../leak").is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("clippy.json", raw)?;
        assert!(digests(root).is_err());
    }
    Ok(())
}
#[test]
fn ancestry_and_tree() -> Result<()> {
    let t = checkout()?;
    let root = t.path();
    let rev = git(root, "HEAD")?;
    let source = git(root, "HEAD^")?;
    let tree = git(root, "HEAD^{tree}")?;
    let head = "b".repeat(40);
    process(root, "record", &rev, 12, "")?;
    let mut data = receipt(root)?;
    data["revision"] = source.clone().into();
    fs::write(report(root, RECEIPT)?, data.to_string())?;
    assert!(process(root, "verify", &rev, 0, "").is_err());
    assert!(process(root, "verify", &rev, 3, &source).is_err());
    assert!(process(root, "verify", &rev, 12, &head).is_err());
    let merge = json!({"sha":source,"verification":{"verified":true},"committer":{"email":"noreply@github.com"},"tree":{"sha":tree},"parents":[{"sha":source},{"sha":head}]});
    let auth = |v: &Value, status: &str| {
        authenticate(root, &rev, &head, 12, |r| match r {
            Commit(s) if s == source => Ok(v.clone()),
            Compare(_, p) if p == source => Ok(json!({"status":status})),
            _ => panic!(),
        })
    };
    assert_eq!(auth(&merge, "")?, json!({"source_revision":source}));
    for pointer in [
        "/sha",
        "/verification/verified",
        "/committer/email",
        "/tree/sha",
        "/parents/1/sha",
        "/parents/0/sha",
    ] {
        let mut m = merge.clone();
        *m.pointer_mut(pointer).unwrap() = Value::Null;
        assert!(auth(&m, "").is_err());
    }
    let mut m = merge.clone();
    m["parents"][0]["sha"] = "f".repeat(40).into();
    auth(&m, "ahead")?;
    assert!(auth(&m, "diverged").is_err());
    data["tree"] = rev.clone().into();
    fs::write(report(root, RECEIPT)?, data.to_string())?;
    assert!(auth(&merge, "").is_err());
    Ok(())
}
#[test]
fn narrow_routes() {
    let s = "a".repeat(40);
    for r in [
        Pulls(&s),
        Runs(&s, true),
        Runs(&s, false),
        Jobs(18),
        Artifacts(18),
        Commit(&s),
        Compare(&s, &s),
    ] {
        assert!(r.path().is_ok())
    }
    for r in [
        Pulls("../"),
        Runs("a", false),
        Jobs(0),
        Artifacts(0),
        Commit("a?"),
        Compare(&s, ".."),
    ] {
        assert!(r.path().is_err());
    }
}
#[test]
fn qualification_and_retries() -> Result<()> {
    let rev = "a".repeat(40);
    let head = "b".repeat(40);
    let repo = json!({"id":1458978069});
    let owner = json!({"id":22142777});
    let pull = json!({"number":12,"merge_commit_sha":rev,"merged_at":"11:00","base":{"ref":"main","repo":repo},"user":owner,"head":{"ref":"topic","repo":repo,"sha":head}});
    let run = json!({"id":18,"head_sha":head,"head_branch":"topic","repository":repo,"head_repository":repo,"event":"pull_request","actor":owner,"path":".github/workflows/ci.yml","status":"completed","conclusion":"success","created_at":"10:00"});
    let jobs=["Rust (macos-latest)","Documentation","Coverage reports"].map(|n|json!({"name":n,"head_sha":head,"conclusion":"success","run_attempt":6,"started_at":"10:20","completed_at":"10:40","steps":[{"name":"Measure all macOS coverage and record the source","conclusion":"success"}]}));
    let a = json!({"id":25,"name":"coverage-reports-1","expired":false,"workflow_run":{"id":18,"head_sha":head},"created_at":"10:39"});
    let sample = json!([[pull],{"workflow_runs":[run]},{"jobs":jobs},{"artifacts":[a]}]);
    let qualify = |v: &Value| {
        select(&rev, false, |r| {
            Ok(v[match r {
                Pulls(_) => 0,
                Runs(_, false) => 1,
                Jobs(18) => 2,
                Artifacts(18) => 3,
                _ => panic!(),
            }]
            .clone())
        })
    };
    assert_eq!(
        qualify(&sample)?,
        json!({"run":18,"artifact":25,"pull_request":12,"head":head})
    );
    for p in [
        "/0/merged_at",
        "/0/head/repo",
        "/0/user",
        "/0/base/ref",
        "/0/merge_commit_sha",
        "/0/number",
    ] {
        let mut v = sample.clone();
        *v[0].pointer_mut(p).unwrap() = Value::Null;
        assert!(qualify(&v).is_err());
    }
    for p in [
        "/0",
        "/1/workflow_runs/0/actor",
        "/2/jobs/0/steps",
        "/2/jobs/0/steps/0/conclusion",
        "/2/jobs/1/conclusion",
        "/2/jobs/2/head_sha",
        "/2/jobs/1/completed_at",
        "/3/artifacts/0/expired",
        "/3/artifacts/0/workflow_run/head_sha",
        "/3/artifacts/0/name",
    ] {
        let mut v = sample.clone();
        *v.pointer_mut(p).unwrap() = Value::Null;
        assert!(qualify(&v).is_err());
    }
    for invalid in [json!("18"), json!(true), json!(-1), json!(0), json!(1.2)] {
        let mut v = sample.clone();
        v[1]["workflow_runs"][0]["id"] = invalid;
        let mut count = 0;
        assert!(
            select(&rev, false, |_| {
                count += 1;
                Ok(v[count - 1].clone())
            })
            .is_err()
        );
        assert_eq!(count, 2);
    }
    let mut v = sample.clone();
    v[3]["artifacts"] = json!([a, a]);
    assert!(qualify(&v).is_err());
    v[3]["artifacts"][0]["created_at"] = "10:19".into();
    qualify(&v)?;
    v[3]["artifacts"][1]["expired"] = true.into();
    assert!(qualify(&v).is_err());
    let mut failed = run.clone();
    failed["id"] = 19.into();
    failed["conclusion"] = "failure".into();
    let mut v = sample;
    v[1]["workflow_runs"] = json!([run, failed]);
    assert!(qualify(&v).is_err());
    let mut main = run;
    main["head_branch"] = "main".into();
    main["event"] = "push".into();
    main["run_attempt"] = 2.into();
    let base = |v: Value| select(&head, true, |_| Ok(json!({"workflow_runs":v})));
    assert_eq!(base(json!([main]))?, json!({"run":18,"attempt":2}));
    let mut newer = main.clone();
    newer["created_at"] = "11:00".into();
    newer["status"] = "queued".into();
    assert!(base(json!([main, newer])).is_err());
    Ok(())
}
