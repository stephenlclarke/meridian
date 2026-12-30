use super::*;
const LEN: usize = 1280 * 720 * 3;
const REGION: [usize; 4] = [70, 260, 620, 460];
fn count([x, y, x2, y2]: [usize; 4], step: usize, f: impl Fn(usize) -> bool) -> usize {
    (y..y2)
        .step_by(step)
        .map(|row| {
            (x..x2)
                .step_by(step)
                .filter(|&col| f((row * 1280 + col) * 3))
                .count()
        })
        .sum()
}
fn contrast(a: &[u8], b: &[u8]) -> bool {
    (0..3).any(|i| a[i].abs_diff(b[i]) >= 24)
}
pub(super) fn changed(a: &[u8], b: &[u8]) -> usize {
    count(REGION, 2, |i| contrast(&a[i..], &b[i..]))
}
pub(super) fn matches(name: &str, b: &[u8], before: &[u8]) -> Result<bool> {
    require(b.len() == LEN, "unexpected frame dimensions")?;
    let bright = |i: usize| b[i..i + 3].iter().all(|&x| x > 105);
    Ok(match name {
        "commander" | "cold-commander" => {
            [67, 87, 107, 127]
                .into_iter()
                .all(|y| count([16, y, 410, y + 14], 2, bright) > 18)
                && count([16, 10, 180, 24], 2, |i| {
                    b[i].min(b[i + 1]) > 165 && b[i + 2] < 145
                }) > 18
                && count([450, 220, 830, 465], 4, bright) == 0
        }
        "system" => {
            count([16, 104, 306, 328], 2, bright) > 40
                && count([490, 180, 1110, 476], 4, |i| {
                    b[i..i + 3].iter().any(|&v| v > 25)
                }) > 500
        }
        "trading" => {
            (124..324)
                .step_by(20)
                .filter(|&y| count([490, y, 645, y + 13], 2, bright) > 5)
                .count()
                >= 8
        }
        "hud" => {
            count([445, 620, 835, 720], 2, |i| {
                b[i + 1] > 165 && b[i].max(b[i + 2]) < 90
            }) > 40
        }
        "mule-opening" => {
            count(REGION, 2, |i| {
                contrast(&b[3 * (260 * 1280 + 70)..], &b[i..])
            }) > 80
        }
        "mule-approach" => before.len() == LEN && changed(before, b) > 200,
        _ => return Err("unknown frame".into()),
    })
}
fn capture(
    app: &mut Child,
    win: &str,
    out: &Path,
    receipt: &mut Value,
    name: &str,
    before: &[u8],
) -> Result<Vec<u8>> {
    receipt["stage"] = json!(name);
    let mut rgb = vec![];
    let attempt = until(app, |_| {
        let pixels = command(&["import", "-window", win, "-depth", "8", "rgb:-"])?;
        let ok = matches(name, &pixels, before)?;
        rgb = pixels;
        Ok(ok.then_some(()))
    });
    let image = format!("{name}{}.ppm", if attempt.is_err() { "-last" } else { "" });
    let path = out.join(&image);
    if !rgb.is_empty() {
        let mut file = File::create_new(&path)?;
        file.write_all(b"P6\n1280 720\n255\n")?;
        file.write_all(&rgb)?
    }
    attempt?;
    let phase = json!({"phase":name,"image":image,"sha256":digest(&path)?,"title":title(win)?});
    receipt["phases"]
        .as_array_mut()
        .ok_or("phases")?
        .push(phase);
    Ok(rgb)
}
pub(super) fn exercise(
    app: &mut Child,
    out: &Path,
    dir: &Path,
    r: &mut Value,
    mode: &str,
) -> Result<()> {
    r["stage"] = json!("map and focus");
    let w = focus(app)?;
    r["x11_window"] = json!(w);
    if mode == "mule" {
        until(app, |_| Ok((title(&w)? == MULE).then_some(())))?;
        let a = capture(app, &w, out, r, "mule-opening", &[])?;
        require(r["phases"][0]["title"] == MULE, "Mule opening title")?;
        let mut keys = vec!["xdotool", "key", "--delay", "30"];
        keys.extend(["period"; 16]);
        command(&keys)?;
        let b = capture(app, &w, out, r, "mule-approach", &a)?;
        r["changed_hull_region_samples"] = json!(changed(&a, &b));
        require(r["phases"][1]["title"] == MULE, "Mule approach title")?;
        press("Escape")?;
    } else {
        let save = dir.join(SAVE);
        if mode == "cold" {
            capture(app, &w, out, r, "cold-commander", &[])?;
            r["save_sha256_at_first_frame"] = json!(digest(&save)?);
            require(
                r["phases"][0]["title"] == COMMANDER
                    && r["phases"][0]["sha256"] == r["fresh_commander_frame_sha256"]
                    && r["save_sha256_at_first_frame"] == r["save_sha256_before_start"],
                "cold commander changed",
            )?;
        } else {
            capture(app, &w, out, r, "commander", &[])?;
            require(
                r["phases"][0]["title"] == COMMANDER && !save.try_exists()?,
                "invalid starter commander",
            )?;
            press("2")?;
            capture(app, &w, out, r, "system", &[])?;
            require(
                r["phases"][1]["title"] == "Meridian | DOCKED | RUNNING | H / ? Help",
                "wrong system title",
            )?;
            press("4")?;
            capture(app, &w, out, r, "trading", &[])?;
            require(
                r["phases"][1]["sha256"] != r["phases"][2]["sha256"],
                "market unchanged",
            )?;
            press("Escape")?;
            capture(app, &w, out, r, "hud", &[])?;
            r["stage"] = json!("cancel quit");
            key_title(app, &w, " | Save and quit?")?;
            key_title(app, &w, " | H / ? Help")?;
            require(!save.try_exists()?, "quit cancellation wrote save")?;
        }
        key_title(app, &w, " | Save and quit?")?;
        press("Return")?;
    }
    r["stage"] = json!("normal quit");
    r["normal_quit_sent"] = json!(true);
    require(
        app.wait_timeout(secs(20))?.is_some_and(|s| s.success())
            && (mode != "mule" || !dir.try_exists()?),
        "quit failed or Mule wrote profile",
    )
}
