use super::*;
use std::os::unix::fs::PermissionsExt;
fn fixture() -> (Value, Value) {
    let run = json!({"workflow_id":419431121,"path":".github/workflows/ci.yml","status":"queued","repository":{"id":1458978069},"head_repository":{"id":1458978069},"actor":{"id":22142777},"triggering_actor":{"id":22142777},"id":5,"run_attempt":2,"event":"pull_request","head_sha":"a".repeat(40)});
    let row = json!({"id":4,"name":"Rust (macos-latest)","labels":["self-hosted","macOS","ARM64","meridian-mbp","meridian-5-2"],"status":"queued","head_sha":run["head_sha"]});
    (run, row)
}
#[test]
fn owner_attempt_labels() -> Result<()> {
    let (r, row) = fixture();
    for p in [
        "/workflow_id",
        "/path",
        "/repository/id",
        "/head_repository",
        "/actor/id",
        "/triggering_actor/id",
        "/status",
        "/event",
        "/head_sha",
    ] {
        let mut v = r.clone();
        *v.pointer_mut(p).ok_or("field")? = Value::Null;
        assert!(!admission::trusted(&v))
    }
    for v in [json!(0), json!(false), json!("1"), json!(-1)] {
        assert!(admission::id(&v).is_err());
    }
    let mut docs = row.clone();
    docs["name"] = json!("Documentation");
    assert_eq!(
        admission::choose(&r, &json!([row, docs]))?
            .ok_or("job")?
            .kind,
        "rust"
    );
    docs["labels"][4] = json!("meridian-5-2-docs");
    assert_eq!(
        admission::choose(&r, &json!([row, docs]))?
            .ok_or("job")?
            .kind,
        "docs"
    );
    for (kind, name) in [
        ("reuse", "Reuse PR validation"),
        ("sonar", "SonarQube (main)"),
    ] {
        let mut main = r.clone();
        docs["name"] = json!(name);
        docs["labels"][4] = json!(format!("meridian-5-2-{kind}"));
        let rows = json!([docs]);
        assert!(admission::choose(&r, &rows)?.is_none());
        main["event"] = json!("push");
        assert!(admission::choose(&main, &rows)?.is_none());
        main["head_branch"] = json!("main");
        assert_eq!(admission::choose(&main, &rows)?.ok_or("main")?.kind, kind)
    }
    Ok(())
}
#[test]
fn isolation_and_assignment() -> Result<()> {
    assert_eq!(
        guest::rules(" inet 192.168.1.1 xxx\n inet 1.2.3.4 x\n inet 1.2.3.4 xxx")?,
        "out @host,out @peers,out 100.64.0.0/10,out 169.254.0.0/16,out 1.2.3.4/32,out 192.168.1.1/32"
    );
    assert!(
        guest::privilege(0, 0o4755)
            && !guest::privilege(501, 0o4755)
            && !guest::privilege(0, 0o755)
    );
    assert!(run(&["--tart".into(), "/tmp/untrusted".into()]).is_err());
    assert!(guest::assigned(&json!({"runner_id":4}), 3).is_err());
    assert!(guest::assigned(&json!({"status":"completed"}), 3).is_err());
    assert!(!guest::assigned(&json!({"runner_id":null}), 3)?);
    assert!(guest::assigned(&json!({"runner_id":3}), 3)?);
    Ok(())
}
fn script(path: &Path, s: &str) -> Result<()> {
    fs::write(
        path,
        format!("#!/bin/sh\nset -eu\ncd \"$(dirname \"$0\")\"\n{s}\n"),
    )?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}
#[test]
fn one_job_with_local_clients() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path();
    let h = Host {
        tart: p.join("tart"),
        gh: p.join("gh"),
        state: p.join("active"),
        stop: Arc::default(),
    };
    let (r, row) = fixture();
    fs::write(p.join("run"), r.to_string())?;
    fs::write(p.join("row"), row.to_string())?;
    script(
        &h.gh,
        r#"case "$2" in
 */workflows/*) echo "[{\"workflow_runs\":[$(cat run)]}]";;
 */attempts/*) echo "{\"jobs\":[$(cat row)]}";;
 */permissions/*) cat policy;;
 */runs/5) cat run;;
 */jobs/4) if test -e post; then echo '{"runner_id":3}'; else cat row; fi;;
 */generate-jitconfig) test "$3 $4 $5 $6" = '--method POST --input -'; cat > post; echo '{"runner":{"id":3},"encoded_jit_config":"onejob"}';;
 */runners/7) test "$4" = DELETE; touch removed;;
 */runners\?*) if test -e removed; then echo '{"runners":[]}'; else echo '{"runners":[{"name":"meridian-job-5-2-deadbeef","id":7},{"name":"other","id":1}]}'; fi;;
 *) exit 1;;
 esac"#,
    )?;
    let j = queued(&h)?.ok_or("queue")?;
    fs::write(p.join("policy"), "{}")?;
    assert!(verify(&h, &j).is_err());
    fs::write(
        p.join("policy"),
        r#"{"approval_policy":"all_external_contributors"}"#,
    )?;
    verify(&h, &j)?;
    fs::write(p.join("row"), "{}")?;
    assert!(verify(&h, &j).is_err());
    fs::write(p.join("row"), row.to_string())?;
    fs::write(&h.state, r#"{"vm":"other"}"#)?;
    assert!(h.cleanup().is_err());
    let name = "meridian-job-5-2-deadbeef";
    fs::write(&h.state, json!({"vm":name}).to_string())?;
    script(
        &h.tart,
        r#"case "$1" in
 run) echo "$@" > flags;exec sleep 20;;
 exec) if test ! -f retry;then touch retry;exit 1;fi;cat version; read -r registration;test "$registration" = onejob;;
 list) cat vms;;
 esac"#,
    )?;
    fs::write(p.join("vms"), json!([{"Name":name}]).to_string())?;
    assert!(h.cleanup().is_err());
    assert!(h.state.exists());
    fs::write(p.join("version"), "old\n")?;
    assert!(h.boot(&j, name, "out @host").is_err());
    assert!(!p.join("post").exists());
    fs::write(p.join("version"), "meridian-admission-v8\n")?;
    h.boot(&j, name, "out @host")?;
    assert!(
        fs::read_to_string(p.join("flags"))?
            .contains("--no-clipboard --net-softnet --net-softnet-block=out @host")
    );
    assert!(fs::read_to_string(p.join("post"))?.contains("meridian-5-2"));
    fs::write(p.join("vms"), "[]")?;
    h.cleanup()?;
    assert!(!h.state.exists() && p.join("removed").exists());
    Ok(())
}
