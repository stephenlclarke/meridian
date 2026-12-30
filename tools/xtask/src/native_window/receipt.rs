use super::*;
pub(super) fn verify_log(log: &str, mule: bool, r: &mut Value) -> Result<()> {
    let adapter = log
        .lines()
        .find(|s| s.starts_with("Meridian adapter: "))
        .ok_or("adapter")?;
    require(["llvmpipe","device_type: Cpu","backend: Vulkan"].iter().all(|s|adapter.contains(s))&&!regex::Regex::new("(?i)Meridian(?: GPU error| graphics device lost|:)|validation error|thread .* panicked|LLVM Profile Error")?.is_match(log),"adapter or renderer error")?;
    r["adapter"] = json!(adapter);
    if mule {
        require(
            !log.contains("Meridian Mule shimmer unavailable:"),
            "shimmer disabled",
        )?;
        let mut rows = log
            .lines()
            .filter_map(|s| s.strip_prefix("MULE_PRESENTED_DRAW_WALL "));
        let v: Value = serde_json::from_str(rows.next().ok_or("missing timings")?)?;
        let n = |k: &str| v[k].as_u64().map(u128::from).ok_or("missing timing");
        let (frames, total, min, max) = (
            n("presentedFrames")?,
            n("totalNanoseconds")?,
            n("minNanoseconds")?,
            n("maxNanoseconds")?,
        );
        require(
            rows.next().is_none()
                && frames >= 2
                && min > 0
                && min <= max
                && max <= total
                && min * frames <= total
                && total <= max * frames,
            "invalid presentation aggregate",
        )?;
        r["presented_draw_wall"] = v;
    }
    Ok(())
}
fn entries(dir: &Path) -> Result<Vec<String>> {
    let mut names = vec![];
    for entry in fs::read_dir(dir)? {
        names.push(entry?.file_name().into_string().map_err(|_| "name")?)
    }
    names.sort();
    Ok(names)
}
pub(super) fn retain(dir: &Path, out: &Path) -> Result<Value> {
    let p = dir.join(SAVE);
    let names = entries(dir)?;
    if p.is_symlink() || !p.is_file() {
        return Ok(json!({"slot_entries":names,"regular_commander":false}));
    }
    let mut data = vec![];
    File::open(&p)?.take(65537).read_to_end(&mut data)?;
    let cut = data.len() > 65536;
    data.truncate(65536);
    let name = if cut {
        "commander.failed.prefix"
    } else {
        "commander.failed.meridian"
    };
    File::create_new(out.join(name))?.write_all(&data)?;
    Ok(
        json!({"slot_entries":names,"regular_commander":true,"artifact":name,"file_bytes":p.metadata()?.len(),"truncated":cut,"retained_sha256":digest(&out.join(name))?}),
    )
}
pub(super) fn observe(observer: &Path, dir: &Path, out: &Path, r: &mut Value) -> Result<String> {
    require(
        entries(dir)? == [SAVE, "session.lock"],
        "expected one isolated save",
    )?;
    let save = workspace(dir, SAVE)?;
    let before = digest(&save)?;
    let stdout = "commander-observed.txt";
    let stderr = "observer.stderr";
    r["observer"] = json!({"argv":[observer,save],"exit_code":null,"status":"starting","stdout":stdout,"stderr":stderr});
    let a = &mut r["observer"];
    let process = Command::new(observer)
        .arg(&save)
        .env(
            "LLVM_PROFILE_FILE",
            dir.parent().ok_or("dir")?.join("observer.profraw"),
        )
        .stdout(File::create_new(out.join(stdout))?)
        .stderr(File::create_new(out.join(stderr))?)
        .spawn();
    if process.is_err() {
        a["status"] = json!("launch failed")
    }
    let mut p = Process(process?);
    a["pid"] = json!(p.0.id());
    let Some(code) = p.0.wait_timeout(secs(10))? else {
        p.0.kill()?;
        a["exit_code"] = json!(status(p.0.wait()?));
        a["status"] = json!("timed out and reaped");
        return Err("observer timeout".into());
    };
    a["status"] = json!("exited");
    a["exit_code"] = json!(status(code));
    let evidence = fs::read_to_string(out.join(stdout))?;
    require(
        code.success()
            && [
                "saved_format=17\n",
                "mode: Docked",
                "credits_tenths=Some(7200)\n",
                "used_tonnes: 0",
                "fuel_units: 130",
            ]
            .iter()
            .all(|s| evidence.contains(s))
            && before == digest(&save)?,
        "starter save verification failed",
    )?;
    Ok(before)
}
fn launch(bin: &Path, tmp: &Path, out: &Path, dir: &Path, mode: &str, r: &mut Value) -> Result<()> {
    let prefix = if mode == "mule" {
        "desktop-mule"
    } else {
        "desktop"
    };
    let log = out.join(if mode.is_empty() {
        "desktop.log".into()
    } else {
        format!("{mode}-desktop.log")
    });
    let stdout = File::create_new(&log)?;
    let mut cmd = desktop(bin, out, tmp, prefix)?;
    if mode == "mule" {
        cmd.env("XDG_DATA_HOME", dir)
            .args(["--internal-mule-validation", "dock"]);
    } else {
        cmd.arg("--save-dir").arg(dir);
    }
    r["argv"] = json!(
        std::iter::once(cmd.get_program())
            .chain(cmd.get_args())
            .map(|s| s.to_string_lossy())
            .collect::<Vec<_>>()
    );
    let mut p = Process(cmd.stdout(stdout.try_clone()?).stderr(stdout).spawn()?);
    r["pid"] = json!(p.0.id());
    let result = frames::exercise(&mut p.0, out, dir, r, mode);
    if p.0.try_wait()?.is_none() {
        p.0.kill()?;
        r["forced_cleanup"] = json!(true);
    }
    let code = status(p.0.wait()?);
    r["exit"] = json!(code);
    r["exit_status"] = json!(if r["forced_cleanup"] == true {
        "forced cleanup"
    } else if code == 0 && r["normal_quit_sent"] == true {
        "normal quit"
    } else {
        "unexpected exit"
    });
    result?;
    r["stage"] = json!("backend and desktop log");
    verify_log(&fs::read_to_string(log)?, mode == "mule", r)?;
    r["stage"] = json!("native LLVM profile");
    let name = profile(out, p.0.id(), prefix)?;
    r["profraw_sha256"] = json!(digest(&out.join(&name))?);
    r["profraw"] = json!(name);
    r["stage"] = json!("complete");
    Ok(())
}
fn initial() -> Value {
    json!({"stage":"launch","pid":null,"exit":null,"normal_quit_sent":false,"forced_cleanup":false,"phases":[]})
}
pub(super) fn journey(
    bin: &Path,
    observer: &Path,
    out: &Path,
    sha: &str,
    commit: &str,
    mule: bool,
) -> Result<()> {
    let start = Instant::now();
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("save");
    let mut r = initial();
    r["commit"] = json!(commit);
    r["viewport"] = json!([1280, 720]);
    r["binary_sha256"] = json!(digest(bin)?);
    let result = (|| -> Result<()> {
        require(r["binary_sha256"] == sha, "desktop changed")?;
        if mule {
            return launch(bin, tmp.path(), out, &dir, "mule", &mut r);
        }
        private(&dir)?;
        launch(bin, tmp.path(), out, &dir, "", &mut r)?;
        r["stage"] = json!("save and observer");
        r["save_sha256"] = json!(observe(observer, &dir, out, &mut r)?);
        r["stage"] = json!("cold Commander startup");
        r["cold"] = initial();
        r["cold"]["save_sha256_before_start"] = r["save_sha256"].clone();
        r["cold"]["fresh_commander_frame_sha256"] = r["phases"][0]["sha256"].clone();
        launch(bin, tmp.path(), out, &dir, "cold", &mut r["cold"])
    })();
    if let Err(e) = &result {
        r["status"] = json!("failed");
        r["failure"] = json!({"type":"native","message":e.to_string()});
        if !mule {
            match retain(&dir, out) {
                Ok(v) => r["failed_save"] = v,
                Err(err) => r["failed_save_retention_error"] = json!(err.to_string()),
            }
        }
    } else {
        r["status"] = json!("passed");
        r["stage"] = json!("complete")
    }
    r["seconds"] = json!(start.elapsed().as_millis() as f64 / 1000.);
    let path = out.join(if mule {
        "mule-native-smoke.json"
    } else {
        "native-smoke.json"
    });
    writeln!(File::create_new(path)?, "{r:#}")?;
    println!("{r}");
    result
}
