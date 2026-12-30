//! Measure the real Medusa raster with the matching native LLVM toolchain.
use crate::{Result, fleet, root};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsStr,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

const SOURCE: &str = "assets/branding/raster.cpp";
// Sonar 6ed5ac47-4ad2-4279-94ac-86ad7e6ae545 at 2c863247beafe98af423b304a023dd869914889a.
const BASELINE: &str = "4fe12b212177234e12fb8a5b8e7bbb7c14124add78739913dfd337de1cc4268b";

fn reports(base: &Path) -> Result<[PathBuf; 2]> {
    let dir = base.join("coverage");
    let paths = [
        dir.join("branding-sonar.xml"),
        dir.join("branding-sonar-llvm.lcov"),
    ];
    for path in [&dir, &paths[0], &paths[1]] {
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(m) if m.is_symlink() => {
                return Err(format!("coverage must not use symlinks: {}", path.display()).into());
            }
            Ok(m) if path == &dir && m.is_dir() => {}
            Ok(m) if path != &dir && m.is_file() => {}
            Ok(_) => return Err(format!("invalid coverage path: {}", path.display()).into()),
        }
    }
    Ok(paths)
}

#[derive(Default)]
struct Measurement {
    covered: Option<bool>,
    branches: usize,
    taken: usize,
}

fn xml(source: &Path, lcov: &str) -> Result<String> {
    let mut active = false;
    let mut rows = BTreeMap::<u32, Measurement>::new();
    for row in lcov.lines() {
        if let Some(filename) = row.strip_prefix("SF:") {
            active = Path::new(filename)
                .canonicalize()
                .as_deref()
                .is_ok_and(|path| path == source);
        } else if row == "end_of_record" {
            active = false;
        } else if active {
            if let Some(values) = row.strip_prefix("DA:") {
                let mut fields = values.split(',');
                let n = fields.next().ok_or("missing line")?.parse()?;
                let hits = fields.next().ok_or("missing hits")?.parse::<u64>()?;
                rows.entry(n).or_default().covered = Some(hits > 0);
            } else if let Some(values) = row.strip_prefix("BRDA:") {
                let fields = values.split(',').collect::<Vec<_>>();
                let [n, _, _, hits] = fields.as_slice() else {
                    return Err("invalid raster branch data".into());
                };
                let line = rows.entry(n.parse()?).or_default();
                line.branches += 1;
                if *hits != "-" && hits.parse::<u64>()? > 0 {
                    line.taken += 1;
                }
            }
        }
    }
    let executed = |number: &u32| rows.get(number).and_then(|m| m.covered) == Some(true);
    let hits = rows.keys().filter(|n| executed(n)).count();
    if hits == 0 {
        return Err("no executed Medusa raster lines".into());
    }
    let code = fs::read_to_string(source)?.replace("\r\n", "\n");
    if fleet::sha(code.as_bytes()) == BASELINE {
        let missing: Vec<_> = (26..=32)
            .chain(34..=40)
            .chain(45..=51)
            .chain([53, 54, 56, 58, 61, 66])
            .chain(75..=80)
            .filter(|n| !executed(n))
            .collect();
        if !missing.is_empty() {
            return Err(format!("missing original Sonar raster lines {missing:?}").into());
        }
    }
    let mut out = format!(
        "<?xml version='1.0' encoding='utf-8'?>\n<coverage version=\"1\"><file path=\"{SOURCE}\">"
    );
    let mut total = 0;
    for (n, m) in rows {
        let Some(covered) = m.covered else { continue };
        total += 1;
        write!(out, "<lineToCover lineNumber=\"{n}\" covered=\"{covered}\"")?;
        if m.branches != 0 {
            write!(
                out,
                " branchesToCover=\"{}\" coveredBranches=\"{}\"",
                m.branches, m.taken
            )?;
        }
        out.push_str(" />");
    }
    out.push_str("</file></coverage>");
    println!("Medusa raster exercised {hits}/{total} executable lines.");
    Ok(out)
}

fn output(cmd: &mut Command) -> Result<String> {
    let data = cmd.output()?;
    if !data.status.success() {
        return Err(format!(
            "{:?} failed ({}): {}",
            cmd.get_program(),
            data.status,
            String::from_utf8_lossy(&data.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(data.stdout)?)
}

fn tool(directory: Option<&Path>, name: &str) -> Result<PathBuf> {
    let path = if let Some(dir) = directory {
        dir.canonicalize()?.join(name)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(output(Command::new("xcrun").args(["--find", name]))?.trim())
    } else {
        env::split_paths(&env::var_os("PATH").ok_or("no PATH")?)
            .map(|dir| dir.join(name))
            .find(|f| f.is_file())
            .ok_or_else(|| format!("missing {name}"))?
    };
    if !path.is_file() {
        return Err(format!("missing LLVM tool {name}").into());
    }
    // Keep the clang++ invocation name even when the compiler is a symlink.
    Ok(std::path::absolute(path)?)
}

pub fn collect(directory: Option<&Path>) -> Result<()> {
    let base = root().canonicalize()?;
    let [report, raw] = reports(&base)?;
    let compiler = tool(directory, "clang++")?;
    let profdata = tool(directory, "llvm-profdata")?;
    let cov = tool(directory, "llvm-cov")?;
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    crate::brand::exercise(dir, &compiler, true)?;
    let mut profiles = Vec::new();
    for file in fs::read_dir(dir)? {
        let path = file?.path();
        if path
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|s| s.starts_with("raster-") && s.ends_with(".profraw"))
        {
            profiles.push(path);
        }
    }
    if profiles.is_empty() {
        return Err("no LLVM profiles from the native renderer test".into());
    }
    profiles.sort();
    let merged = dir.join("raster.profdata");
    output(
        Command::new(profdata)
            .args(["merge", "-sparse"])
            .args(profiles)
            .arg("-o")
            .arg(&merged),
    )?;
    let data = output(
        Command::new(cov)
            .current_dir(&base)
            .arg("export")
            .arg(dir.join("raster.instrumented"))
            .arg("-instr-profile")
            .arg(merged)
            .arg("-format=lcov"),
    )?;
    let result = xml(&base.join(SOURCE), &data)?;
    fs::create_dir_all(base.join("coverage"))?;
    reports(&base)?;
    fs::write(raw, data)?;
    fs::write(report, result)?;
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let directory = match args {
        [] => None,
        [flag, dir] if flag == "--llvm-bin" => Some(Path::new(dir)),
        _ => return Err("branding-coverage [--llvm-bin DIR]".into()),
    };
    collect(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(unix, windows))]
    #[test]
    fn branding_refuses_symlinks_before_opening_either_report() -> Result<()> {
        let scratch = tempfile::tempdir()?;
        let base = scratch.path();
        let paths = reports(base)?;
        let outside = base.join("redirected");
        for link in [base.join("coverage"), paths[0].clone(), paths[1].clone()] {
            fs::create_dir_all(link.parent().ok_or("missing parent")?)?;
            #[cfg(windows)]
            match std::os::windows::fs::symlink_file(&outside, &link) {
                Err(e) if e.raw_os_error() == Some(1314) => {
                    eprintln!("Symlink creation unavailable on this checkout: {e}");
                    return Ok(());
                }
                result => result?,
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&outside, &link)?;
            assert!(reports(base).is_err());
            assert!(!outside.exists());
            fs::remove_file(link)?;
            assert!(paths.iter().all(|p| !p.exists()));
        }
        Ok(())
    }

    #[test]
    fn filters_records_and_orders_line_and_branch_hits() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = dir.path().canonicalize()?.join("raster.cpp");
        fs::write(&src, "fixture")?;
        let input = format!(
            "SF:{}\nDA:8,0\nBRDA:4,0,2,1\nBRDA:4,0,3,-\nDA:4,3,checksum\nend_of_record\nDA:8,3\n",
            src.display()
        );
        assert_eq!(
            xml(&src, &input)?,
            "<?xml version='1.0' encoding='utf-8'?>\n<coverage version=\"1\"><file path=\"assets/branding/raster.cpp\"><lineToCover lineNumber=\"4\" covered=\"true\" branchesToCover=\"2\" coveredBranches=\"1\" /><lineToCover lineNumber=\"8\" covered=\"false\" /></file></coverage>"
        );
        assert!(xml(&src, &input.replace("4,3,", "4,0,")).is_err());
        assert!(xml(&src, &input.replace("BRDA:4,", "BRDA:")).is_err());
        Ok(())
    }

    #[test]
    fn requires_every_originally_uncovered_raster_line() -> Result<()> {
        let source = root().join(SOURCE).canonicalize()?;
        let mut input = format!("SF:{}\n", source.display());
        for n in 1..=80 {
            writeln!(input, "DA:{n},1")?;
        }
        xml(&source, &input)?;
        if fleet::sha(
            fs::read_to_string(&source)?
                .replace("\r\n", "\n")
                .as_bytes(),
        ) == BASELINE
        {
            assert!(xml(&source, &input.replace("DA:80,1", "DA:80,0")).is_err());
        }
        Ok(())
    }
}
