//! Offline mission source, dependency and content checks. No interpreter or game execution.
use super::*;
use crate::{fleet::sha, local::Repository};
use regex::Regex;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};
mod frozen;
mod lock;
#[cfg(test)]
mod tests;
const MS: &str = "crates/meridian-missions";
const MC: &str = "crates/meridian-mission-content";
const REV: &str = "a11fe16924d87d06021816f9037952afcbac08db";
const CORPUS: &str = "3da46b069b5175fe5c5e4a9831fdac391c4de6b4bffe4259132c99800c9929d9";
fn assert_that(ok: bool, error: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error.to_owned().into())
    }
}
fn doc(p: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(p)?)?)
}
fn contained(dir: &Path, name: &str) -> Result<PathBuf> {
    let p = dir.join(name).canonicalize()?;
    assert_that(
        p.starts_with(dir.canonicalize()?) && p.is_file(),
        "non-local artifact",
    )?;
    Ok(p)
}
fn pin(dir: &Path, name: &str, hash: &Value, size: Option<&Value>) -> Result<()> {
    let b = fs::read(contained(dir, name)?)?;
    if hash != &sha(&b) || size.is_some_and(|s| s != b.len()) {
        return Err(format!("changed evidence {name}").into());
    }
    Ok(())
}
fn validate_tree(dir: &Path, source: &Path, pattern: &Regex) -> Result<()> {
    for file in fs::read_dir(dir)? {
        let file = file?;
        let p = file.path();
        if file.file_type()?.is_dir() {
            validate_tree(&p, source, pattern)?;
            continue;
        }
        match p.extension().and_then(|e| e.to_str()) {
            Some("json") => {
                doc(&p)?;
            }
            Some("toml") => {
                toml::from_str::<toml::Value>(&fs::read_to_string(&p)?)?;
            }
            Some("rs") if p.starts_with(source) => assert_that(
                !pattern.is_match(&fs::read_to_string(&p)?),
                "direct unsafe code",
            )?,
            _ => {}
        }
    }
    Ok(())
}
fn verify(root: &Path, reference: Option<&str>) -> Result<Value> {
    let base = root.join(MS);
    let corpus = base.join("tests/compat");
    let manifest = fs::read(corpus.join("MANIFEST.json"))?;
    assert_that(sha(&manifest) == CORPUS, "frozen manifest changed")?;
    let report: Value = serde_json::from_slice(&manifest)?;
    let payloads = array(&report["payloads"])?;
    for p in payloads {
        pin(
            &corpus,
            string(&p["path"])?,
            &p["sha256"],
            Some(&p["bytes"]),
        )?
    }
    let cases = doc(corpus.join("CASES.json"))?;
    let src = fs::read_to_string(base.join("tests/support/compat_cases.rs"))?;
    assert_that(array(&cases)?.len() == 139, "wrong case count")?;
    for c in array(&cases)? {
        assert_that(
            src.contains(&format!("run(\"{}\")", string(&c["id"])?)),
            "missing frozen invocation",
        )?
    }
    let module = fs::read_to_string(base.join("src/module_prelude.lua"))?;
    let fixture = fs::read_to_string(corpus.join("lua/modules-closed-cache.lua"))?;
    assert_that(
        fixture
            .split_once("\n-- ")
            .is_some_and(|(s, _)| s == module),
        "changed prelude",
    )?;
    let notices = doc(base.join("notices/DEPENDENCIES.json"))?;
    let deps = array(&notices["dependencies"])?;
    for d in deps {
        for n in array(&d["notices"])? {
            pin(&base, string(&n["file"])?, &n["sha256"], None)?
        }
    }
    let vendor = doc(base.join("VENDOR.json"))?;
    let patch = &vendor["patch"];
    pin(&base, string(&patch["path"])?, &patch["sha256"], None)?;
    for dep in array(&vendor["dependencies"])? {
        let dir = base
            .join("vendor")
            .join(string(&dep["package"])?)
            .canonicalize()?;
        assert_that(dir.starts_with(base.join("vendor")), "foreign vendor")?;
        for c in array(&dep["changes"])? {
            pin(&dir, string(&c["path"])?, &c["retainedSHA256"], None)?
        }
    }
    validate_tree(
        &base,
        &base.join("src"),
        &Regex::new(r"\bunsafe\s*(?:\{|fn\b|impl\b|extern\b)")?,
    )?;
    let refs = doc(base.join("SOURCE.json"))?;
    let mut checked = 0;
    if let Some(path) = reference {
        let db = Repository::open(Path::new(path))?;
        let allowed = Regex::new(r"^Sources/[A-Za-z0-9_./-]+$")?;
        for item in array(&refs["references"])? {
            let p = string(&item["path"])?;
            assert_that(allowed.is_match(p), "invalid reference path")?;
            let raw = db.blob(REV, p)?;
            assert_that(
                item["bytes"] == raw.len() && item["sha256"] == sha(&raw),
                "pinned original changed",
            )?;
            checked += 1;
        }
    }
    Ok(
        json!({"sharedLock":lock::verify(root)?,"status":"SOURCE_ARTIFACT_CHECK_PASS_ONLY","corpusPayloads":payloads.len(),"frozenInvocationsAuthored":139,"noticePackages":deps.len(),"originalSourcesChecked":checked,"modulePreludeBytes":module.len(),"nativeCompilerTestsClippyCoverage":"UNRUN; existing owner execution required"}),
    )
}
pub(super) fn run(args: &[String]) -> Result<()> {
    let base = root().canonicalize()?;
    if let [cmd, repo, rest @ ..] = args
        && cmd == "freeze"
        && (rest.is_empty() || rest == ["--check"])
    {
        return frozen::run(&base, Path::new(repo), !rest.is_empty());
    }
    let argv = args.iter().map(String::as_str).collect::<Vec<_>>();
    let ["verify", rest @ ..] = argv.as_slice() else {
        return Err("mission verify [--reference DIR] [--workspace-metadata PATH] [--report PATH] | freeze REPO [--check]".into());
    };
    let mut options = BTreeMap::new();
    for arg in rest.chunks(2) {
        let [key, val] = arg else {
            return Err("missing argument".into());
        };
        if !matches!(*key, "--report" | "--reference" | "--workspace-metadata")
            || options.insert(*key, *val).is_some()
        {
            return Err("invalid mission option".into());
        }
    }
    let mut report = verify(&base, options.get("--reference").copied())?;
    if let Some(p) = options.get("--workspace-metadata") {
        report["joinedWorkspace"] = lock::metadata(&fs::read(p)?)?
    }
    let output = format!("{report:#}\n");
    if let Some(path) = options.get("--report") {
        fs::write(path, &output)?
    }
    print!("{output}");
    Ok(())
}
