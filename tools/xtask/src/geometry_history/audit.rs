//! Compare every historical source stage to its own parent and to the archived
//! 92-test crate. Old assertions are checked separately from edit restoration.
use super::{
    archive::{CRATE, IDS, Repository},
    *,
};
use flate2::read::GzDecoder;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::LazyLock;
mod assertions;
mod context;
mod controls;

fn check(condition: bool, message: &str) -> Result<()> {
    if !condition {
        return Err(format!("geometry history: {message}").into());
    }
    Ok(())
}
fn eq(a: &str, b: &str, label: &str) -> Result<()> {
    if a == b {
        return Ok(());
    }
    let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    Err(format!("{label}: historical source differs at byte {at}").into())
}
fn normal(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}
fn same(a: &str, b: &str, label: &str) -> Result<()> {
    eq(&normal(a), &normal(b), label)
}
fn from<'a>(s: &'a str, start: &str) -> Result<&'a str> {
    Ok(&s[s.find(start).ok_or_else(|| format!("missing {start}"))?..])
}
fn before<'a>(s: &'a str, end: &str) -> Result<&'a str> {
    Ok(s.split_once(end).ok_or_else(|| format!("missing {end}"))?.0)
}
fn delimiter(s: &str, left: char, right: char) -> Result<usize> {
    let mut depth = 0usize;
    let (mut quoted, mut escaped) = (false, false);
    for (i, c) in s.char_indices() {
        if quoted {
            if escaped {
                escaped = false
            } else if c == '\\' {
                escaped = true
            } else if c == '"' {
                quoted = false
            }
        } else if c == '"' {
            quoted = true
        } else if c == left {
            depth += 1
        } else if c == right {
            depth = depth.checked_sub(1).ok_or("mismatched source delimiters")?;
            if depth == 0 {
                return Ok(i);
            }
        }
    }
    Err("unclosed source delimiter".into())
}
fn body<'a>(s: &'a str, signature: &str) -> Result<&'a str> {
    let rest = from(s, signature)?;
    let open = rest.find('{').ok_or("missing body")?;
    Ok(&rest[..=open + delimiter(&rest[open..], '{', '}')?])
}
static TEST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\[test\]\s*fn\s+(\w+)\(").unwrap_or_else(|e| panic!("{e}")));
fn read(p: &Path) -> Result<String> {
    fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()).into())
}
fn uncompress(p: &Path) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    GzDecoder::new(fs::File::open(p)?).read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn frozen(base: &Path) -> Result<()> {
    let dir = base.join("fixtures");
    let mut dirs = vec![dir.clone()];
    for item in fs::read_dir(&dir)? {
        let item = item?;
        if item.file_name().to_string_lossy().ends_with("-reference") {
            dirs.push(item.path());
        }
    }
    for path in dirs {
        let f = path.join("FROZEN.json");
        if !f.exists() {
            continue;
        }
        let manifest: Value = serde_json::from_slice(&fs::read(f)?)?;
        for (name, pin) in manifest["files"].as_object().ok_or("no frozen files")? {
            let file = path.join(name);
            let raw = if file.exists() {
                fs::read(&file)?
            } else {
                uncompress(&path.join(format!("{name}.gz")))?
            };
            check(
                pin.get("bytes").is_none_or(|n| n == raw.len())
                    && pin["sha256"]
                        == Sha256::digest(&raw)
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>(),
                name,
            )?;
        }
    }
    Ok(())
}
struct Audit<'a> {
    base: &'a Path,
    git: Repository<'a>,
}
impl Audit<'_> {
    fn source(&self, file: &str) -> Result<String> {
        read(&self.base.join("src").join(file))
    }
    fn reference(&self, stage: &str) -> PathBuf {
        self.base
            .join("fixtures")
            .join(format!("{}-reference", fixture_dir(stage)))
    }
    fn fixture(&self, stage: &str, name: &str) -> Result<String> {
        read(&self.reference(stage).join(name))
    }
    fn prior(&self, stage: &str, name: &str) -> Result<String> {
        self.fixture(stage, &format!("before-{}", name.replace('/', "-")))
    }
    fn at(&self, stage: &str, file: &str) -> Result<String> {
        restore(self.base, stage, file, self.source(file)?)
    }
    fn original(&self, revision: &str, file: &str) -> Result<String> {
        check(
            IDS.contains(&revision),
            "unrecognised historical source parent",
        )?;
        Ok(String::from_utf8(self.git.query(
            &["show", &format!("{revision}:{CRATE}/{file}")],
            &[],
        )?)?)
    }
    fn stage(&self, stage: &str, expected: usize) -> Result<()> {
        let frozen: Value = serde_json::from_str(&self.fixture(stage, "FROZEN.json")?)?;
        let parent = frozen["parent"].as_str().ok_or("no parent")?;
        check(IDS.contains(&parent), "unpinned stage")?;
        let files = self.git.text(&[
            "ls-tree",
            "-r",
            "--name-only",
            parent,
            "--",
            &format!("{CRATE}/src"),
            &format!("{CRATE}/tests"),
        ])?;
        let names = files
            .lines()
            .map(|p| {
                p.strip_prefix("crates/meridian-geometry/")
                    .ok_or("wrong path")
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let old = self.git.sources(parent, &names)?;
        let mut tested = 0;
        for (relative, old) in names.into_iter().zip(old) {
            let name = relative.rsplit('/').next().ok_or("missing name")?;
            let current = read(&self.base.join(relative))?;
            let snapshot = self.reference(stage).join(format!("before-{name}"));
            if snapshot.exists() {
                eq(&old, &read(&snapshot)?, &format!("{stage}/{name} snapshot"))?;
            }
            if current != old {
                let at = match stage {
                    "face-contact" if name.starts_with("convex_section") => None,
                    "face-contact" => Some("cell-index"),
                    "interior-accounting" if name.starts_with("strict_interior") => None,
                    "interior-accounting" => Some("source-work"),
                    "source-work-refusal" if name == "source_work_tests.rs" => None,
                    "source-work-refusal" => Some("convex-sections"),
                    _ => Some(stage),
                };
                if let Some(revision) = at {
                    let rebuilt = restore(self.base, revision, name, current.clone())?;
                    eq(&rebuilt, &old, &format!("{stage}/{name} inverse"))?;
                }
            }
            for m in TEST.captures_iter(&old) {
                tested += 1;
                let sig = format!("fn {}(", &m[1]);
                if (stage == TESTS
                    && &m[1]
                        == "exact_leaf_eligibility_preserves_joint_results_and_reduces_complete_batch_work")
                    || (stage == "face-contact" && name == "convex_section_tests.rs")
                    || (stage == "source-work-refusal" && name == "source_work_tests.rs")
                {
                    continue;
                }
                eq(
                    body(&old, &sig)?,
                    body(&current, &sig)?,
                    &format!("{stage}/{name} {sig}"),
                )?;
            }
        }
        check(
            tested == expected,
            &format!("{stage}: {tested} parent tests, expected {expected}"),
        )?;
        println!("PASS_SOURCE_ONLY: {stage}, {tested} original tests");
        Ok(())
    }
}
pub(super) fn run(root: &Path) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let git = Repository(root);
    git.checkout(tmp.path())?;
    let base = tmp.path().join(CRATE);
    frozen(&base)?;
    let audit = Audit { base: &base, git };
    for (stage, count) in [
        ("cell-index", 76),
        ("convex-sections", 71),
        ("exact-leaf", 88),
        ("exact-leaf-tests", 91),
        ("face-contact", 75),
        ("incremental-run", 55),
        ("interior-accounting", 66),
        ("live-overlap", 50),
        ("live-runs", 52),
        ("parity-index", 58),
        ("proved-visits", 56),
        ("section-control", 84),
        ("separated-sections", 80),
        ("source-work", 67),
        ("source-work-refusal", 71),
        ("spatial-index", 60),
        ("strict-interior", 63),
        ("vertex-dispatch", 88),
        ("vertex-distances", 84),
    ] {
        audit.stage(stage, count)?;
    }
    audit.context()?;
    audit.controls()?;
    audit.assertions()?;
    let files = audit.git.text(&[
        "ls-tree",
        "-r",
        "--name-only",
        IDS[0],
        "--",
        &format!("{CRATE}/src"),
        &format!("{CRATE}/tests"),
    ])?;
    let mut tests = 0;
    for path in files.lines().filter(|s| s.ends_with(".rs")) {
        tests += read(&tmp.path().join(path))?.matches("#[test]").count();
    }
    check(tests == 92, "historical section test inventory")?;
    println!("PASS_SOURCE_ONLY: {} Rust tests at {}", tests, IDS[0]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "fleet-replay")]
    #[test]
    fn maintained_verifiers_replay_the_pinned_section_tree() -> Result<()> {
        run(&root())
    }
    #[test]
    fn edited_fixtures_and_noncanonical_sources_are_rejected() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("fixtures");
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("FROZEN.json"),
            r#"{"files":{"control":{"bytes":3,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}}"#,
        )?;
        fs::write(dir.join("control"), b"abc")?;
        frozen(tmp.path())?;
        fs::write(dir.join("control"), b"abd")?;
        assert!(frozen(tmp.path()).is_err());
        assert!(body("fn incomplete() {", "fn incomplete(").is_err());
        assert_eq!(
            body("fn check(){f(\"}\");} other", "fn check(")?,
            "fn check(){f(\"}\");}"
        );
        assert!(
            controls::ordered(
                "drop(second);drop(first);",
                &["drop(first);", "drop(second);"]
            )
            .is_err()
        );
        Ok(())
    }
}

#[test]
fn retired_reference_bytes_remain_authenticated() -> Result<()> {
    let fixtures = "crates/meridian-geometry/fixtures";
    let frozen = fs::read(root().join(fixtures).join("FROZEN.json"))?;
    assert_eq!(
        crate::fleet::sha(&frozen),
        "8d67a8073ba241d2a84caa9117b37def9803404fb624282a0b1738e1828c8600"
    );
    let v: serde_json::Value = serde_json::from_slice(&frozen)?;
    let mut archived = 0;
    for (name, pin) in v["files"].as_object().ok_or("pins")? {
        let path = format!("{fixtures}/{name}");
        let bytes = if name.ends_with(".py") {
            archived += 1;
            historical_asset(&path)?
        } else {
            fs::read(root().join(&path))?
        };
        assert_eq!(
            bytes.len() as u64,
            pin["bytes"].as_u64().ok_or("length")?,
            "{name}"
        );
        assert_eq!(crate::fleet::sha(&bytes), pin["sha256"], "{name}");
    }
    assert_eq!(archived, 10);
    Ok(())
}
