//! Verify a single original-five construction, including refused work and
//! independently reconstructed field, contact and volume certificates.
mod candidate;
mod export;
#[path = "../../../crates/meridian-geometry/tools/halfplane.rs"]
mod halfplane;
mod terminal;
#[cfg(test)]
mod tests;
use crate::{Result, array, fleet::sha, index, string};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Write,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};
const BASE: &str = "crates/meridian-geometry";
const IDS: [&str; 5] = ["SH010", "SH011", "SH016", "SH017", "SH166"];
const HOST: &str = "tools/xtask/src/original_five.rs";
const ORIGINAL: &str = "6115342c17444e3f368f4a72f1ea9cc578b9fff2d1a0f1ca2f19d33b225ebf66";
fn ensure(ok: bool, reason: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(reason.to_string().into())
    }
}
fn hash(path: &Path) -> Result<String> {
    Ok(sha(&fs::read(path)?))
}
fn save(path: &Path, v: &Value) -> Result<()> {
    let mut f = File::create_new(path)?;
    writeln!(f, "{v:#}")?;
    f.sync_all()?;
    Ok(())
}
fn load(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn original() -> Result<Value> {
    let bytes = include_bytes!("../../../crates/meridian-geometry/fixtures/ORIGINAL-BINDINGS.json");
    ensure(sha(bytes) == ORIGINAL, "original bindings changed")?;
    Ok(serde_json::from_slice(bytes)?)
}
fn files(root: &Path, base: &Path, out: &mut BTreeSet<String>) -> Result<()> {
    for item in fs::read_dir(base)? {
        let p = item?.path();
        ensure(!p.is_symlink(), "redirected file")?;
        if p.is_dir() {
            files(root, &p, out)?;
        } else {
            ensure(p.is_file(), "invalid file")?;
            out.insert(
                p.strip_prefix(root)?
                    .to_str()
                    .ok_or("name")?
                    .replace('\\', "/"),
            );
        }
    }
    Ok(())
}
fn checked(root: &Path, s: &str) -> Result<PathBuf> {
    let mut p = root.to_path_buf();
    for part in Path::new(s).components() {
        ensure(matches!(part, Component::Normal(_)), "invalid path")?;
        p.push(part);
        ensure(!p.is_symlink(), "redirected path")?;
    }
    Ok(p)
}
fn source<'a>(root: &Path, m: &'a Value) -> Result<(&'a str, &'a str)> {
    let read = |names: &[&str]| -> Result<&'a str> {
        let s = string(
            names
                .iter()
                .find_map(|&k| m.get(k))
                .ok_or("missing revision")?,
        )?;
        ensure(
            s.len() == 40
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "invalid revision",
        )?;
        Ok(s)
    };
    let head = read(&["head", "sourceCommit", "commit"])?;
    let tree = read(&["tree", "sourceTree"])?;
    let pins = m["files"].as_object().ok_or("missing files")?;
    let mut required = BTreeSet::new();
    for path in [
        format!("{BASE}/src"),
        "tools/xtask/src/original_five".into(),
    ] {
        files(root, &root.join(path), &mut required)?;
    }
    for path in [
        "Cargo.toml",
        "Cargo.lock",
        HOST,
        "tools/xtask/Cargo.toml",
        "tools/xtask/Cargo.lock",
    ] {
        required.insert(path.into());
    }
    for path in [
        "Cargo.toml",
        "src/bin/original_five.rs",
        "src/lib.rs",
        "src/adapter.rs",
        "src/arrangement.rs",
        "src/budget.rs",
        "src/certificate.rs",
        "src/exact.rs",
        "src/source.rs",
        "tools/halfplane.rs",
        "fixtures/ORIGINAL-BINDINGS.json",
        "integration/WHOLE-FIVE-CRITERIA.json",
    ] {
        required.insert(format!("{BASE}/{path}"));
    }
    for id in IDS {
        required.insert(format!("{BASE}/fixtures/{id}.facets"));
    }
    for name in required {
        ensure(pins.contains_key(&name), &format!("missing binding {name}"))?;
    }
    for (name, pin) in pins {
        ensure(
            hash(&checked(root, name)?)? == string(pin.get("sha256").unwrap_or(pin))?,
            &format!("source mismatch {name}"),
        )?;
    }
    ensure(
        fs::read(root.join(HOST))? == include_bytes!("original_five.rs"),
        "wrong host source",
    )?;
    let fixtures = root.join(BASE).join("fixtures");
    ensure(
        hash(&fixtures.join("ORIGINAL-BINDINGS.json"))? == ORIGINAL,
        "binding mismatch",
    )?;
    for (id, row) in IDS.into_iter().zip(array(&original()?)?) {
        ensure(
            row["id"] == id && hash(&fixtures.join(format!("{id}.facets")))? == row["exportSHA256"],
            "changed original",
        )?;
    }
    Ok((head, tree))
}
fn results(project: &Path, dir: &Path, t: &Value, binding: &Path) -> Result<()> {
    let c = project.join(BASE);
    let mut names = BTreeSet::from(["TERMINAL.json".to_string()]);
    for p in [
        binding.into(),
        c.join("fixtures/ORIGINAL-BINDINGS.json"),
        c.join("integration/WHOLE-FIVE-CRITERIA.json"),
    ] {
        let name = p.file_name().and_then(|x| x.to_str()).ok_or("binding")?;
        ensure(
            hash(&dir.join(name))? == hash(&p)?,
            "stale compiled binding",
        )?;
        names.insert(name.to_string());
    }
    for row in array(&t["cases"])? {
        let id = string(&row["id"])?;
        let name = format!("{id}-CASE.json");
        ensure(load(&dir.join(&name))? == *row, "case differs")?;
        names.insert(name);
        if row["completeCandidateReturned"] == true {
            let mesh = format!("{id}-UNQUALIFIED-CANDIDATE.facets");
            let witness = format!("{id}-WITNESSES.json");
            candidate::verify(
                &fs::read_to_string(c.join(format!("fixtures/{id}.facets")))?,
                &fs::read_to_string(dir.join(&mesh))?,
                &load(&dir.join(&witness))?,
            )?;
            names.extend([mesh, witness]);
        }
    }
    let found = fs::read_dir(dir)?.count();
    let mut paths = BTreeSet::new();
    files(dir, dir, &mut paths)?;
    ensure(
        paths == names && found == names.len(),
        "unexpected result inventory",
    )
}
pub fn run(args: &[String]) -> Result<()> {
    let mut opts = BTreeMap::new();
    for pair in args.as_chunks::<2>().0 {
        ensure(
            opts.insert(pair[0].as_str(), Path::new(&pair[1])).is_none(),
            "duplicate flag",
        )?;
    }
    ensure(args.len() == opts.len() * 2, "missing argument")?;
    let path = |k: &str| {
        opts.get(k)
            .copied()
            .ok_or("expected --project --source-binding --out and --binary or --export-from")
    };
    let project = path("--project")?.canonicalize()?;
    let clock = Instant::now();
    let input = path("--source-binding")?.canonicalize()?;
    let out = path("--out")?;
    ensure(
        opts.len() == 4
            && out.is_absolute()
            && !out.try_exists()?
            && out.parent().ok_or("new output")?.canonicalize()? == out.parent().ok_or("dir")?,
        "new physical output required",
    )?;
    if let Some(raw) = opts.get("--export-from") {
        return export::export(&project, &input, raw, out);
    }
    let bin = path("--binary")?.canonicalize()?;
    let manifest = load(&input)?;
    let (head, tree) = source(&project, &manifest)?;
    let hash_bin = hash(&bin)?;
    let hash_input = hash(&input)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(out)?;
    let binding = out.join("EXECUTION-BINDING.json");
    save(
        &binding,
        &json!({"sourceHead":head,"sourceTree":tree,"sourceManifestSHA256":hash_input,"binary":bin,"binarySHA256":hash_bin,"helperSHA256":hash(&std::env::current_exe()?)?,"sourceFiles":manifest["files"],"declaredBodies":25,"originalCaseCount":5,"limits":{"operations":2000000,"storageMemberships":100000,"rationalBits":4096,"candidateTriangles":512},"scope":"One changed Rust original-five construction and dependent candidate checks","fleetBaseline":{"ships":23,"shipTotal":162,"stations":4,"stationTotal":6}}),
    )?;
    let bound = hash(&binding)?;
    let dir = out.join("results");
    let start = Instant::now();
    let elapsed_at_start = start.duration_since(clock).as_nanos();
    let mut process = Command::new(&bin)
        .current_dir(&project)
        .arg("--out")
        .arg(&dir)
        .arg("--binding")
        .arg(&binding)
        .stdin(Stdio::null())
        .stdout(File::create_new(out.join("stdout.log"))?)
        .stderr(File::create_new(out.join("stderr.log"))?)
        .spawn()?;
    let started = json!({"event":"ACTUAL_RUST_ORIGINAL_FIVE_START","pid":process.id(),"parentPID":std::process::id(),"argv":[bin,"--out",dir,"--binding",binding],"monotonicStartedNanoseconds":elapsed_at_start,"sourceHead":head,"sourceTree":tree,"sourceManifestSHA256":hash_input,"binarySHA256":hash_bin,"executionBindingSHA256":bound,"out":out});
    if let Err(e) = save(&out.join("ACTUAL-START.json"), &started) {
        let _ = process.kill();
        let _ = process.wait();
        return Err(e);
    }
    println!("{started}");
    let code = process.wait()?.code().unwrap_or(-1);
    let elapsed = start.elapsed().as_nanos();
    let mut t = Value::Null;
    let post = (|| -> Result<()> {
        t = load(&dir.join("TERMINAL.json"))?;
        terminal::validate(&t, code)?;
        ensure(
            hash(&binding)? == bound && hash(&bin)? == hash_bin && hash(&input)? == hash_input,
            "changed run inputs",
        )?;
        results(&project, &dir, &t, &binding)?;
        source(&project, &manifest)?;
        Ok(())
    })();
    let exit = if post.is_ok() { code } else { 2 };
    let end = out.join("OWNER-TERMINAL.json");
    save(
        &end,
        &json!({"exitCode":exit,"rustExitCode":code,"monotonicElapsedNanoseconds":elapsed,"inputsAndBinaryUnchanged":post.is_ok(),"postflightError":post.as_ref().err().map(|e|e.to_string()),"actualRustTerminal":t,"sourceHead":head,"sourceTree":tree,"noRetry":true,"all171Accepted":false,"nativeAcceptance":false}),
    )?;
    let mut found = BTreeSet::new();
    files(out, out, &mut found)?;
    let mut artifacts = json!({});
    for name in found {
        let p = out.join(&name);
        artifacts[name] = json!({"sha256":hash(&p)?,"bytes":p.metadata()?.len()});
    }
    let report = out.join("ARTIFACTS.json");
    save(
        &report,
        &json!({"files":artifacts,"sourceHead":head,"sourceTree":tree}),
    )?;
    println!(
        "{}",
        json!({"event":"ACTUAL_RUST_ORIGINAL_FIVE_TERMINAL","exitCode":exit,"terminalSHA256":hash(&end)?,"artifactManifestSHA256":hash(&report)?})
    );
    if let Err(e) = post {
        eprintln!("{e}");
        std::process::exit(2)
    }
    ensure(code == 0, "original geometry blockers retained")
}
