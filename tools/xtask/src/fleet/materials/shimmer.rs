//! Verify same-pose images independently of optional Metal timestamp evidence.
use super::*;
use std::io::Write;
#[cfg(test)]
mod tests;
const POSES: [&str; 3] = ["front", "oblique", "upper"];
const VARIANTS: [&str; 4] = ["solid", "normal", "repeat", "phase"];
const UNSUPPORTED: &str = "unsupported: adapter has no TIMESTAMP_QUERY";
const HEADER: &str = "sample\tstart_tick\tend_tick\tns_per_tick";
fn four(line: &str) -> Result<[&str; 4]> {
    line.split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected four fields".into())
}
fn directions(dir: &Path) -> Result<[Point; 3]> {
    let text = fs::read_to_string(dir.join("hull-local-views.tsv"))?;
    let mut rows = text.lines();
    if rows.next() != Some("pose\tx\ty\tz") {
        return Err("wrong view header".into());
    }
    let mut views = [[0.; 3]; 3];
    for (v, name) in views.iter_mut().zip(POSES) {
        let [label, x, y, z] = four(rows.next().ok_or("missing pose")?)?;
        *v = [x.parse()?, y.parse()?, z.parse()?];
        let n = norm(*v);
        if label != name || !n.is_finite() || (n - 1.).abs() > 1e-6 {
            return Err("invalid eye direction".into());
        }
    }
    let [a, b, c] = views;
    if rows.next().is_some()
        || a[0].abs() >= 0.05
        || a[2] <= 0.9
        || b[0].abs() <= 0.4
        || b[2] <= 0.7
        || c[1] <= 0.6
        || c[2] <= 0.4
    {
        return Err("expected distinct front, oblique and upper views".into());
    }
    Ok(views)
}
fn timing(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines();
    match lines.next() {
        Some(UNSUPPORTED) if lines.next().is_none() => return Ok(json!({"status":"unsupported"})),
        Some(HEADER) => {}
        _ => return Err("invalid GPU timing header or stray samples".into()),
    }
    let (mut first, mut last, mut period) = (0, 0, 0.);
    let mut times = vec![];
    for (i, line) in lines.enumerate() {
        let [sample, a, b, t] = four(line)?;
        let (start, end, ns) = (a.parse::<u64>()?, b.parse::<u64>()?, t.parse::<f64>()?);
        if i == 0 {
            first = start;
            period = ns;
        }
        let elapsed = end.saturating_sub(start) as f64 * ns;
        if i >= 16
            || sample.parse::<usize>()? != i
            || start == 0
            || end <= start
            || end == u64::MAX
            || start < last
            || !elapsed.is_finite()
            || ns <= 0.
            || ns != period
        {
            return Err("invalid or overlapping GPU interval".into());
        }
        last = end;
        times.push(elapsed);
    }
    if times.len() != 16 {
        return Err("expected 16 samples".into());
    }
    times.sort_by(f64::total_cmp);
    Ok(
        json!({"status":"measured","scope":"one shimmer draw and its isolated render-pass attachment load/store","samples":16,"ns_per_tick":period,"first_tick":first,"last_tick":last,"min_ns":times[0],"median_ns":times[7].midpoint(times[8]),"p95_ns":times[15],"max_ns":times[15]}),
    )
}
struct Frame {
    size: [usize; 2],
    data: Vec<u8>,
    digest: String,
}
fn frame(path: &Path) -> Result<Frame> {
    let raw = fs::read(path)?;
    let mut rows = raw.splitn(4, |&x| x == b'\n');
    if rows.next() != Some(b"P6") {
        return Err("expected P6".into());
    }
    let dims = std::str::from_utf8(rows.next().ok_or("missing dimensions")?)?;
    let parts = dims.split_whitespace().collect::<Vec<_>>();
    let [w, h] = parts.as_slice() else {
        return Err("expected width and height".into());
    };
    let size = [w.parse::<usize>()?, h.parse::<usize>()?];
    if rows.next() != Some(b"255") || size.contains(&0) {
        return Err("invalid crop".into());
    }
    let data = rows.next().ok_or("pixels missing")?;
    if size[0].checked_mul(size[1]).and_then(|n| n.checked_mul(3)) != Some(data.len()) {
        return Err("invalid pixel count".into());
    }
    Ok(Frame {
        size,
        data: data.to_vec(),
        digest: sha(&raw),
    })
}
fn pose(dir: &Path, name: &str, eye: Point, write: bool) -> Result<Value> {
    let mut frames = vec![];
    let mut hashes = json!({});
    for variant in VARIANTS {
        let f = frame(&dir.join(format!("{name}-{variant}.ppm")))?;
        hashes[variant] = json!(f.digest);
        frames.push(f);
    }
    let [w, h] = frames[0].size;
    if frames.iter().any(|f| f.size != [w, h])
        || frames[0].data.iter().all(|&x| x == 0)
        || frames[1].data != frames[2].data
    {
        return Err("inconsistent crop, missing solid or unstable repeat".into());
    }
    let mut out = json!({"crop_pixels":[w,h],"hull_local_viewer_direction":eye,"sha256":hashes});
    let mut images = vec![];
    for (effect, a, b, bound) in [
        ("shimmer", 0, 1, 24),
        ("shifted_shimmer", 0, 3, 24),
        ("phase", 1, 3, 7),
    ] {
        let mut changed = 0;
        let mut peak = 0;
        let diff = write && effect != "shifted_shimmer";
        let mut pixels = vec![];
        for (x, y) in frames[a]
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .zip(frames[b].data.as_chunks::<3>().0)
        {
            let delta = [0, 1, 2].map(|i| x[i].abs_diff(y[i]));
            changed += usize::from(delta != [0; 3]);
            peak = peak.max(delta.into_iter().max().unwrap_or_default());
            if diff {
                pixels.extend(delta.map(|d| d.saturating_mul(16)))
            }
        }
        if peak > bound {
            return Err(format!("{name} exceeds {effect} bound").into());
        }
        out[effect] = json!({"changed_pixels":changed,"peak_channel_delta":peak});
        if diff {
            images.push((effect, pixels))
        }
    }
    for (effect, pixels) in images {
        let mut file = fs::File::create_new(dir.join(format!("{name}-{effect}-delta-16x.ppm")))?;
        write!(file, "P6\n{w} {h}\n255\n")?;
        file.write_all(&pixels)?;
    }
    Ok(out)
}
fn verify(dir: &Path, write: bool, times: Option<&Path>) -> Result<Value> {
    let mut out = json!({});
    let mut last = None::<Value>;
    for (name, eye) in POSES.into_iter().zip(directions(dir)?) {
        let mut image = pose(dir, name, eye, write)?;
        if let Some(folder) = times {
            let t = timing(&folder.join(format!("{name}-gpu.tsv")))?;
            if let Some(prev) = last
                && (prev["status"] != t["status"]
                    || prev["ns_per_tick"] != t["ns_per_tick"]
                    || t["first_tick"].as_u64() < prev["last_tick"].as_u64())
            {
                return Err("inconsistent capability, period or overlapping poses".into());
            }
            image["gpu_timing"] = t.clone();
            last = Some(t);
        }
        out[name] = image;
    }
    if ["shimmer", "phase"]
        .iter()
        .any(|&key| POSES.iter().all(|&n| out[n][key]["changed_pixels"] == 0))
    {
        return Err("no temporal modulation".into());
    }
    Ok(out)
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let (folder, flags) = args
        .split_first()
        .ok_or("materials shimmer DIR [--timing-dir DIR] [--write-diffs]")?;
    let mut flags = flags.iter();
    let (mut write, mut times) = (false, None);
    while let Some(key) = flags.next() {
        match key.as_str() {
            "--write-diffs" if !write => write = true,
            "--timing-dir" if times.is_none() => {
                times = Some(Path::new(flags.next().ok_or("missing timestamps")?))
            }
            _ => return Err("invalid option".into()),
        }
    }
    println!("{:#}", verify(Path::new(folder), write, times)?);
    Ok(())
}
