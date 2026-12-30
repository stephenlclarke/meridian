//! Release jobs run on different filesystems. Bind both sets of line hits
//! to the same repository paths and ensure neither native contribution is lost.
use crate::Result;
use std::{collections::BTreeMap, fs, path::Path};
type Hits = BTreeMap<String, BTreeMap<usize, u64>>;
fn parse(raw: &str) -> Result<Hits> {
    let mut out = Hits::new();
    let mut source = None;
    for row in raw.lines() {
        if let Some(path) = row.strip_prefix("SF:") {
            let stem = "tools/xtask/src/";
            let path = path.replace('\\', "/");
            source = path
                .rsplit_once(stem)
                .map(|(_, file)| format!("{stem}{file}"));
        } else if row == "end_of_record" {
            source = None
        } else if let (Some(name), Some(data)) = (&source, row.strip_prefix("DA:")) {
            let mut fields = data.split(',');
            let line = fields.next().ok_or("missing line")?.parse::<usize>()?;
            let hits = fields.next().ok_or("missing hits")?.parse::<u64>()?;
            let count = out
                .entry(name.clone())
                .or_default()
                .entry(line)
                .or_default();
            *count = count.checked_add(hits).ok_or("hit count overflow")?;
        }
    }
    Ok(out)
}
fn merge(linux: &str, windows: &str) -> Result<String> {
    let mut all = Hits::new();
    let mut needed = vec![];
    for (data, win) in [(linux, false), (windows, true)] {
        let hits = parse(data)?;
        for file in ["mod.rs", "http.rs", "windows.rs"] {
            if !win && file == "windows.rs" {
                continue;
            }
            let path = format!("tools/xtask/src/studio/{file}");
            if !hits
                .get(&path)
                .is_some_and(|lines| lines.values().any(|&n| n > 0))
            {
                return Err(format!("no native coverage contribution for {path}").into());
            }
        }
        for (name, lines) in hits {
            let dest = all.entry(name.clone()).or_default();
            for (line, n) in lines {
                if n > 0 {
                    needed.push((name.clone(), line));
                }
                let count = dest.entry(line).or_default();
                *count = count.checked_add(n).ok_or("overflow")?;
            }
        }
    }
    let mut data = String::new();
    for (name, lines) in all {
        data += &format!("SF:{name}\n");
        for (number, count) in &lines {
            data += &format!("DA:{number},{count}\n");
        }
        data += &format!(
            "LF:{}\nLH:{}\nend_of_record\n",
            lines.len(),
            lines.values().filter(|&&n| n > 0).count()
        )
    }
    let merged = parse(&data)?;
    for (name, line) in needed {
        if !merged
            .get(&name)
            .and_then(|m| m.get(&line))
            .is_some_and(|&n| n > 0)
        {
            return Err("lost release coverage".into());
        }
    }
    Ok(data)
}
pub fn run(dir: &Path) -> Result<()> {
    let out = merge(
        &fs::read_to_string(dir.join("studio.lcov"))?,
        &fs::read_to_string(dir.join("windows-studio.lcov"))?,
    )?;
    fs::write(dir.join("release-tools.lcov"), out)?;
    Ok(())
}
#[test]
fn both_platforms_contribute_exact_lines() -> Result<()> {
    let linux = "SF:/repo/tools/xtask/src/studio/mod.rs\nDA:1,2\nend_of_record\nSF:tools/xtask/src/studio/http.rs\nDA:4,4\nend_of_record\n";
    let win = format!(
        "{}SF:C:\\repo\\tools\\xtask\\src\\studio\\windows.rs\nDA:7,5\nend_of_record\n",
        linux.replace("DA:1", "DA:2")
    );
    let merged = merge(linux, &win)?;
    for record in ["DA:1,2", "DA:2,2", "DA:4,8", "DA:7,5"] {
        assert!(merged.contains(record));
    }
    assert!(merge(linux, linux).is_err());
    assert!(merge("", &win).is_err());
    Ok(())
}
