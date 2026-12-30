pub(crate) mod definition;
mod http;
pub(crate) mod package;
#[cfg(test)]
mod smoke;
pub(crate) mod surface;
use crate::*;
use definition::{encode, parse, prepare};
use serde_json::json;
use std::{
    fs,
    io::{BufRead, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use tempfile::tempdir;

struct Studio {
    sample: Value,
    reference: Value,
    validator: PathBuf,
    game: Option<PathBuf>,
    running: Arc<Mutex<()>>,
}

impl Studio {
    fn validate(&self, v: &Value) -> Result<(Value, bool)> {
        let dir = tempdir()?;
        let input = dir.path().join("input");
        let output = dir.path().join("report");
        fs::write(&input, encode(v)?)?;
        let mode = if v["schema"] == 2 {
            "inspect"
        } else {
            "validate"
        };
        let status = Command::new(&self.validator)
            .arg(mode)
            .arg(input)
            .arg("--report")
            .arg(&output)
            .output()?;
        if !matches!(status.status.code(), Some(0 | 1)) {
            return Err("could not run validator".into());
        }
        let report = parse(&fs::read(output)?)?;
        let valid = status.status.success() && report["valid"] == true;
        Ok((report, valid))
    }
    fn showroom(&self, v: &Value) -> Result<()> {
        let game = self.game.as_ref().ok_or("No game inspector installed")?;
        let temp = tempdir()?;
        let package = temp.path().join("ship.hull.json");
        let profile = temp.path().join("profile");
        fs::write(&package, encode(v)?)?;
        fs::create_dir(&profile)?;
        let running = self.running.clone();
        let game = game.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let guard = match running.try_lock() {
                Ok(lock) => lock,
                Err(_) => {
                    let _ = tx.send(Err("Close the open Showroom".to_owned()));
                    return;
                }
            };
            let Ok(mut child) = Command::new(game)
                .current_dir(temp.path())
                .arg("--save-dir")
                .arg(profile)
                .arg("--inspect-hull-package")
                .arg(package)
                .arg("--open-authored-showroom")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .spawn()
            else {
                drop(temp);
                drop(guard);
                let _ = tx.send(Err("Could not start the Showroom".to_owned()));
                return;
            };
            let mut ready = false;
            let mut failure = String::from("Showroom closed before rendering");
            if let Some(stdout) = child.stdout.take() {
                for line in std::io::BufReader::new(stdout)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if !ready && !line.trim().is_empty() {
                        failure = line.trim().chars().take(512).collect();
                    }
                    if !ready && line.trim() == "MERIDIAN_HULL_STUDIO_READY" {
                        ready = true;
                        let _ = tx.send(Ok(()));
                    }
                }
            }
            let _ = child.wait();
            drop(temp);
            drop(guard);
            if !ready {
                let _ = tx.send(Err(failure));
            }
        });
        rx.recv_timeout(Duration::from_secs(45))??;
        Ok(())
    }
}

// Pin the parent directory before creating or publishing a CLI export.
#[cfg(unix)]
fn export(target: &Path, bytes: &[u8]) -> Result<()> {
    export_with(target, bytes, || Ok(()))
}
#[cfg(unix)]
fn export_with(target: &Path, bytes: &[u8], before: impl FnOnce() -> Result<()>) -> Result<()> {
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, open, openat, renameat, statat, unlinkat};
    use std::path::Component;
    let file = target.file_name().ok_or("missing file name")?;
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY;
    #[cfg(target_os = "macos")]
    let flags = flags | OFlags::from_bits_retain(0x40000000); // O_SEARCH
    #[cfg(target_os = "linux")]
    let flags = flags | OFlags::PATH;
    let mut dir = open(
        if target.is_absolute() { "/" } else { "." },
        flags,
        Mode::empty(),
    )?;
    let mut parent = target.parent().ok_or("missing parent")?.to_path_buf();
    if cfg!(target_os = "macos")
        && (parent.starts_with("/var/folders") || parent.starts_with("/tmp"))
    {
        parent = Path::new("/private").join(parent.strip_prefix("/")?);
    }
    for part in parent.components() {
        match part {
            Component::RootDir | Component::CurDir => {}
            Component::Normal(name) => dir = openat(&dir, name, flags, Mode::empty())?,
            _ => return Err("parent traversal refused".into()),
        }
    }
    match statat(&dir, file, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {}
        Err(rustix::io::Errno::NOENT) => {}
        _ => return Err("unsafe export target".into()),
    }
    let tmp = format!(
        ".meridian-{}.tmp",
        tempfile::Builder::new()
            .tempfile()?
            .path()
            .file_name()
            .ok_or("temporary name")?
            .to_string_lossy()
    );
    let mut new = fs::File::from(openat(
        &dir,
        &tmp,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    let publish = || -> Result<()> {
        new.write_all(bytes)?;
        new.sync_all()?;
        drop(new);
        before()?;
        renameat(&dir, &tmp, &dir, file)?;
        Ok(())
    };
    let result = publish();
    if result.is_err() {
        let _ = unlinkat(&dir, &tmp, AtFlags::empty());
    }
    result
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::export;

pub fn run(args: &[String]) -> Result<()> {
    let mut iter = args.iter();
    let mut port = 0;
    let mut browser = true;
    let mut validator = root().join("target/release/meridian-hull-tool");
    let (mut game, mut sample, mut target) = (None, None, None);
    while let Some(flag) = iter.next() {
        let mut value = || iter.next().ok_or("missing option argument");
        match flag.as_str() {
            "--validator" => validator = PathBuf::from(value()?),
            "--game" => game = Some(fs::canonicalize(value()?)?),
            "--definition" => sample = Some(definition::local(Path::new(value()?))?),
            "--port" => port = value()?.parse()?,
            "--no-browser" => browser = false,
            "--export" => target = Some(Path::new(value()?)),
            _ => return Err(format!("Unknown option {flag}").into()),
        }
    }
    let validator = validator.canonicalize()?;
    if !validator.is_file() {
        return Err("missing validator".into());
    }
    if game.is_none() {
        game =
            Some(validator.with_file_name(format!("meridian-desktop{}", env::consts::EXE_SUFFIX)))
                .filter(|p| p.is_file());
    }
    let reference = definition::example()?;
    let studio = Studio {
        sample: sample.unwrap_or_else(|| reference.clone()),
        reference,
        validator,
        game,
        running: Arc::default(),
    };
    if let Some(path) = target {
        let v = prepare(studio.sample.clone())?;
        if v["schema"] == 2 {
            return Err("archive export refused".into());
        }
        let (report, valid) = studio.validate(&v)?;
        if !valid {
            return Err("invalid export".into());
        }
        export(path, &encode(&v)?)?;
        println!("{report}");
        return Ok(());
    }
    http::serve(&studio, port, browser)?;
    // Do not delete a running inspector's private profile on Studio shutdown.
    drop(
        studio
            .running
            .lock()
            .map_err(|_| "inspector monitor failed")?,
    );
    Ok(())
}

/// Check measured statement hits, not just the existence of a coverage file.
pub(crate) fn coverage(path: &Path) -> Result<()> {
    let lcov = fs::read_to_string(path)?;
    for (file, code, marker) in [
        ("http.rs", include_str!("http.rs"), "let js = "),
        (
            "http.rs",
            include_str!("http.rs"),
            "let mut data = match parse(body)",
        ),
        (
            "mod.rs",
            include_str!("mod.rs"),
            "let output = dir.path().join(\"report\")",
        ),
    ] {
        let line = code
            .lines()
            .position(|s| s.contains(marker))
            .ok_or("missing Studio coverage marker")?
            + 1;
        let name = Path::new("src/studio").join(file);
        let hit = lcov.split("end_of_record").any(|s| {
            s.lines().any(|row| {
                row.strip_prefix("SF:")
                    .is_some_and(|f| Path::new(f).ends_with(&name))
            }) && s.lines().any(|r| {
                r.strip_prefix(&format!("DA:{line},"))
                    .and_then(|v| v.split(',').next()?.parse::<u64>().ok())
                    .is_some_and(|n| n > 0)
            })
        });
        if !hit {
            return Err(format!("missing measured Studio coverage for {file}:{line}").into());
        }
    }
    println!("Studio HTTP GET, POST and validator executed");
    Ok(())
}
