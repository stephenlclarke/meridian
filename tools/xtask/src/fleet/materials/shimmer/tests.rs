use super::*;
const VIEW: &str = "pose\tx\ty\tz\nfront\t0\t0\t1\noblique\t0.6\t0\t0.8\nupper\t0\t0.8\t0.6\n";
fn image(d: &Path, name: &str, key: &str, r: u8) -> Result<()> {
    fs::write(
        d.join(format!("{name}-{key}.ppm")),
        [b"P6\n1 1\n255\n".as_slice(), &[r, 0, 0]].concat(),
    )?;
    Ok(())
}
fn fixture() -> Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let d = dir.path();
    fs::write(d.join("hull-local-views.tsv"), VIEW)?;
    for name in POSES {
        for (variant, r) in VARIANTS.into_iter().zip([10, 14, 14, 15]) {
            image(d, name, variant, r)?
        }
        fs::write(
            d.join(format!("{name}-gpu.tsv")),
            format!("{UNSUPPORTED}\n"),
        )?;
    }
    Ok(dir)
}
fn samples(first: usize, period: u32) -> String {
    let mut s = format!("{HEADER}\n");
    for i in 0..16 {
        let start = first + i * 20;
        s += &format!("{i}\t{start}\t{}\t{period}\n", start + i + 1)
    }
    s
}
#[test]
fn immutable_deltas_and_repeat() -> Result<()> {
    let dir = fixture()?;
    let d = dir.path();
    let v = verify(d, true, Some(d))?;
    assert_eq!(v["front"]["gpu_timing"], json!({"status":"unsupported"}));
    assert_eq!(
        v["front"]["shimmer"],
        json!({"changed_pixels":1,"peak_channel_delta":4})
    );
    assert_eq!(
        v["front"]["phase"],
        json!({"changed_pixels":1,"peak_channel_delta":1})
    );
    assert!(fs::read(d.join("front-shimmer-delta-16x.ppm"))?.ends_with(&[64, 0, 0]));
    assert!(verify(d, true, None).is_err());
    for red in [255, 23] {
        image(d, "front", "phase", red)?;
        assert!(verify(d, false, None).is_err())
    }
    image(d, "front", "phase", 15)?;
    image(d, "front", "repeat", 13)?;
    assert!(verify(d, false, None).is_err());
    image(d, "front", "repeat", 14)?;
    for name in POSES {
        image(d, name, "phase", 14)?
    }
    assert!(verify(d, false, None).is_err());
    fs::write(
        d.join("hull-local-views.tsv"),
        VIEW.replace("0.6\t0\t0.8", "0\t0\t1"),
    )?;
    assert!(directions(d).is_err());
    Ok(())
}
#[test]
fn timing_intervals_and_capability() -> Result<()> {
    let dir = fixture()?;
    let d = dir.path();
    for (i, name) in POSES.iter().enumerate() {
        fs::write(
            d.join(format!("{name}-gpu.tsv")),
            samples(100 + i * 1000, 2),
        )?
    }
    let results = verify(d, false, Some(d))?;
    let t = &results["oblique"]["gpu_timing"];
    for (k, n) in [
        ("min_ns", 2.),
        ("median_ns", 17.),
        ("p95_ns", 32.),
        ("ns_per_tick", 2.),
    ] {
        assert_eq!(num(&t[k])?, n)
    }
    assert_eq!(
        sha(format!("{results:#}\n").as_bytes()),
        "92e59dae58d6ee95df22a11817968478dbe5e78f467dc5610151a2f4d1c65cbb"
    );
    let front = d.join("front-gpu.tsv");
    let valid = samples(100, 2);
    fs::remove_file(&front)?;
    assert!(verify(d, false, Some(d)).is_err());
    assert!(verify(d, false, None)?["front"].get("gpu_timing").is_none());
    for bad in [
        valid.replace("100\t101", "100\t99"),
        valid.replace("100\t101", "100\t18446744073709551615"),
        valid.replace("120\t122", "100\t102"),
        valid.lines().take(16).collect::<Vec<_>>().join("\n"),
        format!("{UNSUPPORTED}\n0\t1\t2\t2\n"),
        UNSUPPORTED.to_owned(),
    ] {
        fs::write(&front, bad)?;
        assert!(verify(d, false, Some(d)).is_err());
        verify(d, false, None)?;
    }
    fs::write(front, valid)?;
    for bad in [samples(400, 2), samples(1100, 3)] {
        fs::write(d.join("oblique-gpu.tsv"), bad)?;
        assert!(verify(d, false, Some(d)).is_err())
    }
    Ok(())
}
