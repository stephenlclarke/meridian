use super::{archives::*, *};
pub fn component(c: &str) -> bool {
    let dev = c
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    !c.ends_with([' ', '.'])
        && !c.contains(['<', '>', '"', '|', '?', '*'])
        && !matches!(
            dev.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        )
        && !["LPT", "COM"].iter().any(|p| {
            dev.strip_prefix(p)
                .is_some_and(|s| s.chars().count() == 1 && "123456789¹²³".contains(s))
        })
}
pub fn pe(b: &[u8], program: bool) -> Result<()> {
    let off = u32le(b, 60)?;
    let h = b.get(off..).ok_or("PE offset")?;
    require(
        b.starts_with(b"MZ")
            && (64..=1048576).contains(&off)
            && h.starts_with(b"PE\0\0")
            && u16le(h, 4)? == 0x8664
            && u16le(h, 24)? == 0x20b,
        "expected x64 PE32+",
    )?;
    if !program {
        return Ok(());
    }
    let n = u16le(h, 6)?;
    let len = u16le(h, 20)?;
    let f = u16le(h, 22)?;
    require(
        (1..=96).contains(&n) && len >= 112 && f & 0x2002 == 2 && h.len() >= 24 + len + n * 40,
        "invalid PE executable tables",
    )?;
    let opt = &h[24..24 + len];
    let entry = u32le(opt, 16)?;
    let align = u32le(opt, 32)?;
    let raw = u32le(opt, 36)?;
    let image = u32le(opt, 56)?;
    let headers = u32le(opt, 60)?;
    require(
        raw.is_power_of_two()
            && align >= raw
            && if align < 4096 {
                align == raw
            } else {
                (512..=65536).contains(&raw)
            },
        "bad PE alignment",
    )?;
    require(
        entry > 0
            && (off + 24 + len + 40 * n..=b.len()).contains(&headers)
            && 112 + 8 * u32le(opt, 108)? <= len
            && image.is_multiple_of(align)
            && headers.is_multiple_of(raw),
        "invalid PE dimensions",
    )?;
    let mut end = headers.next_multiple_of(align);
    let mut spans = vec![];
    let mut found = false;
    for s in h[24 + len..24 + len + 40 * n].as_chunks::<40>().0 {
        let v = u32le(s, 8)?;
        let pos = u32le(s, 12)?;
        let size = u32le(s, 16)?;
        let start = u32le(s, 20)?;
        require(
            v.max(size) > 0 && pos >= end && pos.is_multiple_of(align),
            "invalid PE virtual section",
        )?;
        end = pos + v.max(size).next_multiple_of(align);
        require(end <= image, "PE section exceeds image")?;
        if size > 0 {
            require(
                start >= headers
                    && start + size <= b.len()
                    && start.is_multiple_of(raw)
                    && size.is_multiple_of(raw),
                "invalid PE raw section",
            )?;
            spans.push((start, start + size));
            found |= u32le(s, 36)? & 0x20000000 != 0 && (pos..pos + v.min(size)).contains(&entry);
        }
    }
    spans.sort_unstable();
    require(
        found && spans.windows(2).all(|s| s[0].1 <= s[1].0),
        "invalid PE entry point or overlapping sections",
    )
}
pub fn profile(b: &[u8]) -> Result<String> {
    require(b.len() <= 4096, "oversized launcher")?;
    let s = std::str::from_utf8(b)?.replace("\r\n", "\n");
    let name = s
        .strip_prefix(concat!(
            "@echo off\nsetlocal\npushd \"%~dp0\" || exit /b 1\n",
            "\"%~dp0bin\\meridian-desktop.exe\" --save-dir \"%~dp0"
        ))
        .and_then(|v| {
            v.strip_suffix(
                "\"\nset \"MERIDIAN_EXIT=%ERRORLEVEL%\"\npopd\nexit /b %MERIDIAN_EXIT%\n",
            )
        })
        .ok_or("unapproved launcher")?;
    require(
        name.len() <= 255 && regex::Regex::new(r"^saves-[a-z0-9]+(-[a-z0-9]+)*$")?.is_match(name),
        "invalid save profile",
    )?;
    Ok(name.to_string())
}
pub fn verify(raw: &[u8], pins: &notices::Pins) -> Result<()> {
    let members = decode(raw, true, false)?;
    let launch = "Launch Meridian.cmd";
    let mut scripts = members.keys().filter(|p| {
        p.rsplit('/')
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case(launch))
    });
    let path = scripts.next().ok_or("missing launcher")?;
    let root = path.strip_suffix(launch).ok_or("misspelt launcher")?;
    require(
        scripts.next().is_none() && root.matches('/').count() <= 1,
        "ambiguous launcher",
    )?;
    let saves = format!("{root}{}", profile(file(&members, path)?)?).to_lowercase();
    require(
        !members.keys().any(|p| {
            let p = p.to_lowercase();
            p == saves
                || p.strip_prefix(&saves)
                    .is_some_and(|tail| tail.starts_with('/') && tail.len() > 1)
        }),
        "occupied profile",
    )?;
    file(&members, &format!("{root}README.txt"))?;
    pe(
        file(&members, &format!("{root}bin/meridian-desktop.exe"))?,
        true,
    )?;
    pins.verify(&members, root, &["notices/"], false)
}
