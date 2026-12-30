use super::*;
use geometry::Outputs;
use std::{env, io::Write, process::Command};

pub const ARCHIVE: &str = "4392dd6eb5a289145c88e5cef3ec3f83552d7920d9dc3bbb3331b8539c11ec9a";
pub const MEMBER: &str = "fleet-design-v2/ships/SH001.toml";
pub const HELP: &str = "mule import --snapshot PATH --proposal PATH --archive PATH [--check]\nSet MERIDIAN_MULE_SOURCE_ROOT to the approved parent of all three inputs.";
pub const SOURCES: [&str; 5] = [
    "Sources/L337Core/Resources/Ships/SH001.toml",
    "replacement-hulls/SH001-design.toml",
    "docs/milestones/fleet-physical/creator-ownership-records/SH001.json",
    "Sources/L337Core/Resources/OriginalFleetPhysical/SH001.json",
    "LICENSE",
];

fn contract(bytes: &[u8], pin: &str) -> Result<Vec<u8>> {
    ensure!(sha(bytes) == pin, "changed R3 archive");
    // Only hand the verified copy to the platform archive reader. Do not
    // reopen the input path or extract archive-controlled filenames.
    #[cfg(any(target_os = "macos", windows))]
    let output = {
        let mut archive = tempfile::tempfile()?;
        archive.write_all(bytes)?;
        std::io::Seek::rewind(&mut archive)?;
        #[cfg(target_os = "macos")]
        let exe = "/usr/bin/tar";
        #[cfg(windows)]
        let exe = "tar.exe";
        Command::new(exe)
            .args(["-xOf", "-", MEMBER])
            .stdin(std::process::Stdio::from(archive))
            .output()?
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let output = {
        let mut archive = tempfile::NamedTempFile::new()?;
        archive.write_all(bytes)?;
        Command::new("unzip")
            .arg("-p")
            .arg(archive.path())
            .arg(MEMBER)
            .output()?
    };
    ensure!(
        output.status.success(),
        "cannot extract pinned contract: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output.stdout)
}

pub fn publish(root: &Path, outputs: &Outputs, check: bool) -> Result<()> {
    let folder = checked(root, Path::new(ASSET), true)?;
    for (name, data) in outputs {
        let path = folder.join(name);
        if check || path.try_exists()? || path.is_symlink() {
            checked(&folder, Path::new(name), false)?;
            if check {
                ensure!(
                    fs::read(&path)? == *data,
                    "changed packaged Mule output: {name}"
                );
            }
        }
    }
    if !check {
        for (name, data) in outputs {
            fs::write(folder.join(name), data)?;
        }
    }
    Ok(())
}
pub fn approved(path: Option<PathBuf>) -> Result<PathBuf> {
    let root = path
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or("set MERIDIAN_MULE_SOURCE_ROOT to an approved Mule source directory")?
        .canonicalize()?;
    ensure!(root.is_dir(), "approved root must be a directory");
    Ok(root)
}
pub fn execute(
    root: &Path,
    base: &Path,
    args: &[String],
    pin: &str,
    read_archive: impl FnOnce(&Path) -> Result<Vec<u8>>,
) -> Result<Value> {
    let mut flags = BTreeMap::new();
    let mut check = false;
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--check" => check = true,
            "--snapshot" | "--proposal" | "--archive" => {
                let value = iter.next().ok_or(HELP)?;
                ensure!(
                    flags.insert(flag.as_str(), Path::new(value)).is_none(),
                    "duplicate {flag}"
                );
            }
            _ => return Err(HELP.into()),
        }
    }
    ensure!(flags.len() == 3, "{HELP}");
    let snapshot = checked(base, flags["--snapshot"], true)?;
    let proposal = checked(base, flags["--proposal"], true)?;
    let archive = checked(base, flags["--archive"], false)?;
    let mut inputs = Outputs::new();
    for (i, path) in SOURCES.iter().enumerate() {
        let dir = if i == 1 { &proposal } else { &snapshot };
        inputs.push((geometry::INPUTS[i], read(dir, path)?));
    }
    inputs.push(("contract.toml", contract(&read_archive(&archive)?, pin)?));
    let (outputs, _) = geometry::encode(inputs)?;
    publish(root, &outputs, check)?;
    Ok(
        json!({"status":"SOURCE_BYTES_AND_VERTEX_ENCODING_ONLY","vertices":{"detailed":4360,"native":984},"envelopeOrConstructorExecuted":false}),
    )
}
pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return Ok(());
    }
    let base = approved(env::var_os("MERIDIAN_MULE_SOURCE_ROOT").map(PathBuf::from))?;
    let result = execute(root, &base, args, ARCHIVE, |p| Ok(fs::read(p)?))?;
    println!("{result}");
    Ok(())
}
