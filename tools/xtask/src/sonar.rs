//! Check the effective project policy before invoking the main scanner.
use crate::{Result, Value};
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
};

const SETTINGS: &str = "https://sonarcloud.io/api/settings/values?component=stephenlclarke_Meridian&keys=sonar.leak.period";

fn validate(data: &[u8]) -> Result<()> {
    let body = data
        .strip_suffix(b"\n200")
        .ok_or("Sonar settings request was unsuccessful")?;
    let response: Value = serde_json::from_slice(body)?;
    let settings = response["settings"]
        .as_array()
        .ok_or("Missing Sonar settings")?;
    if !settings
        .iter()
        .any(|item| item["key"] == "sonar.leak.period" && item["value"] == "previous_version")
    {
        return Err("Sonar new-code policy must be Previous version".into());
    }
    Ok(())
}

fn credentials(token: &str) -> Result<String> {
    if token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\\' | b':'))
    {
        return Err("A valid SONAR_TOKEN is required for main analysis".into());
    }
    Ok(format!("user = \"{token}:\"\n"))
}

pub fn run() -> Result<()> {
    let input = credentials(&env::var("SONAR_TOKEN")?)?;
    // Send Basic credentials over stdin only. Ignore user configuration and
    // reject redirects, including responses that happen to contain valid JSON.
    let mut child = Command::new("/usr/bin/curl")
        .env_remove("SONAR_TOKEN")
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "30",
            "--proto",
            "=https",
            "--write-out",
            "\n%{http_code}",
            "--config",
            "-",
            SETTINGS,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("missing curl input")?
        .write_all(input.as_bytes())?;
    let result = child.wait_with_output()?;
    if !result.status.success() {
        return Err("Could not retrieve Sonar settings".into());
    }
    validate(&result.stdout)?;
    println!("Verified: Previous version");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_verified_effective_previous_version_passes() {
        let ok = r#"{"settings":[{"key":"sonar.leak.period","value":"previous_version"}]}"#;
        assert!(validate(format!("{ok}\n200").as_bytes()).is_ok());
        for payload in [
            ok.replace("previous_version", "30"),
            ok.replace("sonar.leak.period", "other"),
            "{}".into(),
            "bad json".into(),
        ] {
            assert!(validate(format!("{payload}\n200").as_bytes()).is_err());
        }
        assert!(validate(format!("{ok}\n302").as_bytes()).is_err());
    }
    #[test]
    fn credentials_cannot_add_curl_options() -> Result<()> {
        for value in ["", "test\nurl = bad", "token\"", "\\", "secret:pass"] {
            assert!(credentials(value).is_err())
        }
        assert_eq!(credentials("sqp_abc-123")?, "user = \"sqp_abc-123:\"\n");
        Ok(())
    }
}

#[test]
fn excluded_archives_are_independently_pinned() -> Result<()> {
    let root = crate::root();
    let configuration = std::fs::read_to_string(root.join("sonar-project.properties"))?;
    let files = Command::new("git")
        .current_dir(&root)
        .args([
            "ls-files",
            "-z",
            "assets/fleet",
            "crates/meridian-geometry/fixtures",
        ])
        .output()?;
    if !files.status.success() {
        return Err("archive inventory".into());
    }
    let files = String::from_utf8(files.stdout)?;
    let mut count = 0;
    for pat in configuration
        .lines()
        .map(|s| s.trim().trim_end_matches('\\').trim_end_matches(','))
    {
        let fleet = pat.starts_with("assets/fleet/");
        if !fleet
            && !(pat.starts_with("crates/meridian-geometry/fixtures/")
                && (pat.ends_with("/before-*.rs") || pat.ends_with("/compiled-*-control.rs")))
        {
            continue;
        }
        let pattern = regex::escape(pat)
            .replace(r"\*\*/", "(?:.*/)?")
            .replace(r"\*", "[^/]*");
        let re = regex::Regex::new(&format!("^{pattern}$"))?;
        let first = count;
        for name in files.split('\0').filter(|n| re.is_match(n)) {
            let path = root.join(name);
            let leaf = path.file_name().and_then(|s| s.to_str()).ok_or("fixture")?;
            assert!(!matches!(leaf, "MANIFEST.json" | "FROZEN.json"));
            let (manifest, key) = if fleet {
                ("MANIFEST.json", "legacyInputs")
            } else {
                ("FROZEN.json", "files")
            };
            let v: Value = serde_json::from_slice(&std::fs::read(path.with_file_name(manifest))?)?;
            let data = std::fs::read(&path)?;
            assert_eq!(v[key][leaf]["bytes"], data.len(), "{name}");
            assert_eq!(v[key][leaf]["sha256"], crate::fleet::sha(&data), "{name}");
            count += 1;
        }
        assert!(count > first, "unmatched {pat}");
    }
    assert!(count > 0);
    Ok(())
}
