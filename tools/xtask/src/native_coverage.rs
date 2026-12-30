//! Require positive LCOV counts on the real desktop adapters and Mule draws.
//! Only the coverage reports and the checked-out sources supply line numbers.
use crate::{Result, root};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const APP: &str = "crates/meridian-desktop/src/app.rs";
const RENDERER: &str = "crates/meridian-desktop/src/renderer.rs";
const GPU: &str = "crates/meridian-desktop/src/mule_render/gpu.rs";
const ADAPTERS: [(&str, &str, usize); 3] = [
    (APP, "r.map(Renderer::logical_viewport)", 1),
    (RENDERER, "let scale = self.window.scale_factor();", 2),
    (
        RENDERER,
        "|bytes| self.queue.write_buffer(&self.hud_vertices, 0, bytes),",
        1,
    ),
];
const DRAWS: [&str; 8] = [
    "queue.write_texture(",
    "let solid = pipeline(false);",
    "let shimmer = pipeline(true);",
    "queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&data));",
    "pass.set_pipeline(&self.solid);",
    "pass.draw(0..VERTEX_COUNT as u32, 0..1);",
    "pass.set_pipeline(&self.shimmer);",
    "pass.draw(0..3, 0..1);",
];
const BASELINE: usize = 267;
type Hits = BTreeMap<usize, u64>;

fn read(base: &Path, relative: &str) -> Result<String> {
    let path = base.join(relative);
    if path.canonicalize()? != path {
        return Err(format!("refusing redirected input {relative}").into());
    }
    Ok(fs::read_to_string(path)?)
}

fn hits(data: &str, file: &str) -> Result<Hits> {
    let mut active = false;
    let mut counts = Hits::new();
    for line in data.lines() {
        if let Some(name) = line.strip_prefix("SF:") {
            active = Path::new(&name.replace('\\', "/")).ends_with(file);
        } else if line == "end_of_record" {
            active = false;
        } else if active && let Some(record) = line.strip_prefix("DA:") {
            let mut fields = record.split(',');
            let n = fields.next().ok_or("missing line")?.parse()?;
            let n_hits = fields.next().ok_or("missing hits")?.parse::<u64>()?;
            let count = counts.entry(n).or_default();
            *count = (*count).max(n_hits);
        }
    }
    Ok(counts)
}

fn observed(
    source: &str,
    file: &str,
    counts: &Hits,
    marker: &str,
    expected: usize,
) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    for (i, text) in source.lines().enumerate() {
        if text.trim() == marker {
            let n = i + 1;
            let count = counts.get(&n).copied().unwrap_or_default();
            if count == 0 {
                return Err(format!("native coverage missing for {file}:{n}: {marker}").into());
            }
            rows.push(json!({"line":n,"hits":count}));
        }
    }
    if rows.len() != expected {
        return Err(format!("missing or duplicate source marker in {file}: {marker}").into());
    }
    Ok(rows)
}

fn adapters(base: &Path, lcov: &str) -> Result<Value> {
    let mut output = json!({});
    for file in [APP, RENDERER] {
        let source = read(base, file)?;
        let counts = hits(lcov, file)?;
        for (_, marker, count) in ADAPTERS.iter().filter(|(p, _, _)| *p == file) {
            output[file][marker] = Value::Array(observed(&source, file, &counts, marker, *count)?);
        }
    }
    Ok(output)
}

fn mule(source: &str, lcov: &str) -> Result<Value> {
    let counts = hits(lcov, GPU)?;
    let mut markers = json!({});
    for marker in DRAWS {
        markers[marker] = observed(source, GPU, &counts, marker, 1)?.remove(0);
    }
    let missed: Vec<_> = counts
        .iter()
        .filter_map(|(&i, &n)| (n == 0).then_some(i))
        .collect();
    Ok(
        json!({"source":GPU,"covered":counts.len()-missed.len(),"executable":counts.len(),
        "original_sonar_uncovered":BASELINE,"markers":markers,"uncovered_lines":missed}),
    )
}

fn require_threshold(report: &Value) -> Result<()> {
    let covered = crate::index(&report["covered"])?;
    let executable = crate::index(&report["executable"])?;
    if covered * 5 < executable.max(BASELINE) * 4 {
        return Err(
            format!("Mule native coverage is below 80 percent: {covered}/{executable}").into(),
        );
    }
    Ok(())
}

pub fn run() -> Result<()> {
    let base = root().canonicalize()?;
    let summary = adapters(&base, &read(&base, "coverage/native/desktop.lcov")?)?;
    println!("{summary:#}");
    let draws = mule(
        &read(&base, GPU)?,
        &read(&base, "coverage/native/mule-desktop.lcov")?,
    )?;
    println!("{draws:#}");
    require_threshold(&draws)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fmt::Write};
    struct Case {
        temp: tempfile::TempDir,
        lcov: String,
        rows: Vec<(&'static str, usize, &'static str)>,
    }
    impl Case {
        fn new() -> Result<Self> {
            let temp = tempfile::tempdir()?;
            let mut lcov = String::new();
            let mut rows = Vec::new();
            for file in [APP, RENDERER] {
                let path = temp.path().join(file);
                fs::create_dir_all(path.parent().ok_or("missing parent")?)?;
                fs::copy(root().join(file), &path)?;
                writeln!(lcov, "SF:{}", path.display())?;
                for (i, line) in fs::read_to_string(path)?.lines().enumerate() {
                    for (src, marker, _) in ADAPTERS {
                        if file == src && line.trim() == marker {
                            let n = i + 1;
                            rows.push((file, n, marker));
                            writeln!(lcov, "DA:{n},0\nDA:{n},3")?;
                        }
                    }
                }
                writeln!(lcov, "end_of_record")?;
            }
            assert_eq!(rows.len(), 4);
            Ok(Self { temp, lcov, rows })
        }
        fn check(&self, lcov: &str) -> Result<Value> {
            adapters(&self.temp.path().canonicalize()?, lcov)
        }
    }

    #[test]
    fn requires_positive_hits_for_every_native_adapter() -> Result<()> {
        let case = Case::new()?;
        let report = case.check(&case.lcov)?;
        let mut observed = 0;
        for (file, marker, count) in ADAPTERS {
            let rows = crate::array(&report[file][marker])?;
            assert_eq!(rows.len(), count);
            assert!(rows.iter().all(|row| row["hits"] == 3));
            observed += rows.len();
        }
        assert_eq!(observed, 4);
        assert_eq!(case.check(&case.lcov.replace('/', "\\"))?, report);
        Ok(())
    }

    #[test]
    fn rejects_zero_or_missing_hits_on_each_boundary() -> Result<()> {
        let case = Case::new()?;
        for &(_, n, marker) in &case.rows {
            let zero = case.lcov.replace(&format!("DA:{n},3"), "");
            for changed in [&zero, &zero.replace(&format!("DA:{n},0"), "")] {
                let err = case.check(changed).err().ok_or("missing hit accepted")?;
                assert!(err.to_string().contains(marker));
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_missing_or_duplicate_source_markers() -> Result<()> {
        let case = Case::new()?;
        for (file, marker, _) in ADAPTERS {
            let path = case.temp.path().join(file);
            let text = fs::read_to_string(&path)?;
            for changed in [text.replacen(marker, "", 1), format!("{text}\n{marker}\n")] {
                fs::write(&path, changed)?;
                assert!(case.check(&case.lcov).is_err());
            }
            fs::write(path, text)?;
        }
        Ok(())
    }

    #[test]
    fn helper_scale_and_other_queue_do_not_count() -> Result<()> {
        let case = Case::new()?;
        let source = fs::read_to_string(root().join(RENDERER))?;
        let mut other = format!("SF:{RENDERER}\n");
        for text in [
            "to_logical::<f64>(scale_factor())",
            ".write_buffer(&self.projection,",
        ] {
            let i = source
                .lines()
                .position(|s| s.contains(text))
                .ok_or("missing helper")?;
            writeln!(other, "DA:{},9", i + 1)?;
        }
        for &(file, n, _) in &case.rows {
            if file == RENDERER {
                let changed = case.lcov.replace(&format!("DA:{n},3"), "") + &other;
                assert!(case.check(&changed).is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn requires_mule_upload_draws_and_coverage_floor() -> Result<()> {
        let source = fs::read_to_string(root().join(GPU))?;
        let markers: BTreeSet<_> = source
            .lines()
            .enumerate()
            .filter_map(|(i, line)| DRAWS.contains(&line.trim()).then_some(i + 1))
            .collect();
        assert_eq!(markers.len(), 8);
        let mut high = format!("SF:{GPU}\n");
        let mut low = high.clone();
        for n in markers.union(&(1..=267).collect()) {
            let marked = markers.contains(n);
            writeln!(high, "DA:{n},{}", u8::from(marked || *n < 230))?;
            writeln!(low, "DA:{n},{}", u8::from(marked))?;
        }
        require_threshold(&mule(&source, &high)?)?;
        for n in markers {
            let missing = high.replace(&format!("DA:{n},1\n"), &format!("DA:{n},0\n"));
            assert!(mule(&source, &missing).is_err());
        }
        assert!(require_threshold(&mule(&source, &low)?).is_err());
        assert!(require_threshold(&json!({"covered":213,"executable":213})).is_err());
        assert!(require_threshold(&json!({"covered":240,"executable":300})).is_ok());
        Ok(())
    }
}
