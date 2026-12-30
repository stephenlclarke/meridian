//! Small separate executable for the sparse CI checkout. No game build required.
mod github;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const FILES: &[&str] = &[
    "lcov.info",
    "clippy.json",
    "hull-studio.lcov",
    "branding-sonar.xml",
    "geometry.json",
    "rust-geometry.json",
    "fleet-cache.json",
];
const RECEIPT: &str = "ci-evidence.json";
fn sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn report(root: &Path, name: &str) -> Result<PathBuf> {
    let dir = root.join("coverage");
    let file = dir.join(name);
    if dir.is_symlink()
        || file.is_symlink()
        || !dir.is_dir()
        || file.parent() != Some(&dir)
        || file.try_exists()? && !file.is_file()
    {
        return Err("unsafe coverage path".into());
    }
    Ok(file)
}
fn digests(root: &Path) -> Result<Value> {
    let mut map = json!({});
    for name in FILES {
        let mut file = fs::File::open(report(root, name)?)?;
        let mut hash = Sha256::new();
        let mut block = [0u8; 65536];
        if file.metadata()?.len() == 0 {
            return Err(format!("no measurements in {name}").into());
        }
        loop {
            let n = file.read(&mut block)?;
            if n == 0 {
                break;
            }
            hash.update(&block[..n]);
        }
        map[*name] = hash
            .finalize()
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<String>()
            .into();
    }
    Ok(map)
}
fn escape(s: &str, name: &str) -> Result<String> {
    if name.ends_with(".json") {
        let q = serde_json::to_string(s)?;
        Ok(q[1..q.len() - 1].to_owned())
    } else if name.ends_with(".xml") {
        Ok(s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"))
    } else {
        Ok(s.into())
    }
}
fn rebind(root: &Path, origin: &str) -> Result<()> {
    let target = root.to_str().ok_or("invalid checkout")?;
    for name in FILES {
        let file = report(root, name)?;
        let before = escape(origin, name)?;
        let after = escape(target, name)?;
        let mut text = fs::read_to_string(&file)?;
        if name.ends_with(".xml") {
            text = text.replace(
                &format!("<source>{before}</source>"),
                &format!("<source>{after}</source>"),
            );
        }
        fs::write(
            file,
            text.replace(&format!("{before}/"), &format!("{after}/")),
        )?;
    }
    Ok(())
}
fn git(root: &Path, key: &str) -> Result<String> {
    let p = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "--verify", key])
        .output()?;
    let s = String::from_utf8(p.stdout)?.trim().to_owned();
    if !p.status.success() || !sha(&s) {
        return Err("invalid checkout identity".into());
    }
    Ok(s)
}
fn receipt(root: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(report(root, RECEIPT)?)?)?)
}
fn process(root: &Path, mode: &str, revision: &str, pr: u64, source: &str) -> Result<()> {
    if revision != git(root, "HEAD")? {
        return Err("wrong checked out revision".into());
    }
    let tree = git(root, "HEAD^{tree}")?;
    let reports = digests(root)?;
    if mode == "record" {
        let data = json!({"revision":revision,"tree":tree,"pull_request":pr,"checkout":root,"reports":reports});
        fs::write(
            report(root, RECEIPT)?,
            serde_json::to_string_pretty(&data)? + "\n",
        )?;
        return Ok(());
    }
    let data = receipt(root)?;
    if data["tree"] != tree || data["reports"] != reports {
        return Err("coverage digest or Git tree mismatch".into());
    }
    if pr != 0 {
        if !sha(source) || data["pull_request"] != pr || data["revision"] != source {
            return Err("unproven merged PR".into());
        }
    } else if data["revision"] != revision {
        return Err("wrong recorded revision".into());
    }
    let origin = data["checkout"].as_str().ok_or("missing checkout")?;
    let dir = Path::new(origin);
    if !dir.is_absolute()
        || dir.parent().is_none()
        || dir
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("invalid originating checkout".into());
    }
    if mode == "rebind" && root != dir {
        rebind(root, origin)?;
    }
    Ok(())
}
fn main() -> Result<()> {
    let root = env::current_dir()?.canonicalize()?;
    let mut args = env::args().skip(1);
    let mode = args.next().ok_or("missing mode")?;
    let local = matches!(mode.as_str(), "record" | "verify" | "rebind");
    let rev = if local {
        args.next().ok_or("missing revision")?
    } else if mode == "geometry" {
        env::var("BASE")?
    } else {
        env::var("GITHUB_SHA")?
    };
    let mut pr = 0;
    let mut source = String::new();
    let mut head = String::new();
    while let Some(k) = args.next() {
        let v = args.next().ok_or("missing option")?;
        match k.as_str() {
            "--pull-request" => pr = v.parse()?,
            "--source-revision" => source = v,
            "--head" => head = v,
            _ => return Err("unknown argument".into()),
        }
    }
    if local {
        return process(&root, &mode, &rev, pr, &source);
    }
    let result = match mode.as_str() {
        "authenticate" => github::authenticate(&root, &rev, &head, pr, github::api)?,
        "select" | "geometry" => match github::select(&rev, mode == "geometry", github::api) {
            Ok(v) => v,
            Err(_) => {
                println!("No eligible coverage. Run the complete checks.");
                return Ok(());
            }
        },
        _ => return Err("unknown mode".into()),
    };
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(env::var_os("GITHUB_OUTPUT").ok_or("missing output file")?)?;
    for (k, v) in result.as_object().ok_or("invalid evidence")? {
        if let Some(n) = v.as_u64() {
            writeln!(file, "{k}={n}")?
        } else {
            writeln!(
                file,
                "{k}={}",
                v.as_str().filter(|s| sha(s)).ok_or("invalid SHA")?
            )?
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
