use super::*;
#[test]
fn client_readiness_and_loss() -> Result<()> {
    let d = tempfile::tempdir()?;
    for (i, record) in ["", "1 ", "0 100\n", "1 1 1\n", "1 2\nextra", "1 1\n"]
        .iter()
        .enumerate()
    {
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            &format!("read -r line; printf '%s' '{record}'; exit 0"),
        ]);
        if i == 5 {
            cmd = Command::new("/bin/sh");
            cmd.args(["-c", "read -r line;echo 1 1;read -r end"]);
        }
        let mut started = false;
        let result = session(cmd, File::create_new(d.path().join(i.to_string()))?, || {
            started = true;
            Ok(())
        });
        assert_eq!(started, i == 5);
        assert_eq!(result.is_ok(), i == 5);
    }
    for (i, script) in [
        "printf '1 2\\n'; exec sleep 0.1",
        "printf '1 2\\n';read -r end",
    ]
    .iter()
    .enumerate()
    {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", &format!("read -r line; {script}")]);
        let mut started = false;
        assert!(
            session(cmd, tempfile::tempfile()?, || {
                started = true;
                if i == 0 {
                    thread::sleep(Duration::from_millis(300));
                    Ok(())
                } else {
                    Err("signal".into())
                }
            })
            .is_err()
        );
        assert!(started);
    }
    Ok(())
}
#[test]
fn bounds_and_deadlines() -> Result<()> {
    let (send, recv) = mpsc::channel();
    send.send(b"12 ".to_vec())?;
    send.send(b"34\n".to_vec())?;
    assert_eq!(record(&recv, 128, secs(1))?, b"12 34\n");
    for n in [128, 129] {
        send.send(vec![b'0'; n])?;
        assert!(record(&recv, 128, secs(1)).is_err())
    }
    send.send(b"12".to_vec())?;
    assert!(record(&recv, 128, Duration::from_millis(10)).is_err());
    drop(send);
    assert!(record(&recv, 128, secs(1)).is_err());
    Ok(())
}
#[test]
fn pixels_and_movement() -> Result<()> {
    let mut v = vec![0; 1280 * 720 * 3];
    let black = v.clone();
    for name in [
        "commander",
        "cold-commander",
        "system",
        "hud",
        "trading",
        "mule-opening",
        "mule-approach",
    ] {
        assert!(!frames::matches(name, &v, &black)?);
    }
    let mut paint = |x, y, w, h, rgb: &[u8]| {
        for row in y..y + h {
            for col in x..x + w {
                let i: usize = (row * 1280usize + col) * 3;
                v[i..i + 3].copy_from_slice(rgb)
            }
        }
    };
    paint(16usize, 10usize, 160usize, 14usize, &[255, 255, 0]);
    for y in [67, 87, 107, 127] {
        paint(16, y, 100, 14, &[220; 3])
    }
    assert!(frames::matches("commander", &v, &[])?);
    v[3 * (220 * 1280 + 450)..3 * (220 * 1280 + 450) + 3].fill(255);
    assert!(!frames::matches("commander", &v, &[])?);
    v.fill(255);
    assert!(frames::matches("trading", &v, &[])? && frames::matches("system", &v, &[])?);
    assert!(!frames::matches("mule-opening", &v, &[])?);
    v[3 * (260 * 1280 + 70)..3 * (260 * 1280 + 70) + 3].fill(0);
    assert!(
        frames::matches("mule-opening", &v, &[])? && frames::matches("mule-approach", &v, &black)?
    );
    for rgb in v.as_chunks_mut::<3>().0 {
        rgb.copy_from_slice(&[0, 255, 0])
    }
    assert!(frames::matches("hud", &v, &[])?);
    assert!(frames::matches("hud", &v[..3], &[]).is_err());
    Ok(())
}
#[test]
fn observer_and_failure() -> Result<()> {
    let d = tempfile::tempdir()?;
    let out = tempfile::tempdir()?;
    let dir = d.path();
    for name in ["../bad", "/tmp"] {
        assert!(workspace(dir, name).is_err())
    }
    std::os::unix::fs::symlink(out.path(), dir.join("bad"))?;
    assert!(workspace(dir, "bad/file").is_err());
    fs::remove_file(dir.join("bad"))?;
    fs::write(dir.join(SAVE), vec![1; 70000])?;
    fs::write(dir.join("session.lock"), "")?;
    let mut r = json!({});
    assert!(receipt::observe(Path::new("/usr/bin/false"), dir, out.path(), &mut r).is_err());
    assert_eq!(r["observer"]["status"], "exited");
    assert!(out.path().join("observer.stderr").is_file());
    let v = receipt::retain(dir, out.path())?;
    assert_eq!(v["truncated"], true);
    assert_eq!(
        fs::metadata(out.path().join("commander.failed.prefix"))?.len(),
        65536
    );
    assert!(profile(dir, 1, "desktop").is_err());
    Ok(())
}
#[test]
fn timing_and_log() -> Result<()> {
    let log = "Meridian adapter: llvmpipe device_type: Cpu backend: Vulkan\n";
    let row = "MULE_PRESENTED_DRAW_WALL {\"presentedFrames\":2,\"minNanoseconds\":3,\"maxNanoseconds\":4,\"totalNanoseconds\":7}\n";
    let valid = format!("{log}{row}");
    receipt::verify_log(&valid, true, &mut json!({}))?;
    for text in [
        log.into(),
        valid.replace(":2", ":1"),
        valid.replace(":7", ":9"),
        valid.replace("Cpu", "Gpu"),
        format!("{valid}{row}"),
        format!("{valid}Meridian Mule shimmer unavailable:"),
        format!("{valid}LLVM Profile Error"),
        format!("{valid}validation error"),
    ] {
        assert!(receipt::verify_log(&text, true, &mut json!({})).is_err())
    }
    Ok(())
}
