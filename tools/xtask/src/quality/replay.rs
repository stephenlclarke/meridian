//! Run pinned, independent hull producers without interpreting manifest text as shell commands.
//! Verify all declared inputs before selecting any shard or reusing a local result.
use super::*;
use crate::{fleet::sha, studio::definition::parse};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

const MEASURE: &str =
    "cargo run --quiet --locked --release -p meridian-geometry --bin hull-measure --";
const XTASK: &str = "cargo run --quiet --locked --manifest-path tools/xtask/Cargo.toml --";
const SOURCE: &str = "crates/meridian-geometry/src/bin/hull-measure/";
const ART: &str = "tools/xtask/src/fleet/art.rs";
const CASES: &[u8] = include_bytes!("replay/cases.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    hulls: Vec<String>,
    reports: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct Job {
    name: String,
    tool: String,
    args: Vec<String>,
    digest: String,
    measured: Option<String>,
}
impl Job {
    fn new(folder: &str, file: &str, recipe: &str, digest: &str) -> Result<Self> {
        let id = folder.get(..5).ok_or("invalid folder")?;
        let mut args = recipe.split_ascii_whitespace();
        let tool = args.next().ok_or("missing driver")?;
        let args = args.map(|v| v.replace("{id}", id)).collect::<Vec<_>>();
        if !matches!(tool, "xtask" | "measure")
            || args.is_empty()
            || file.contains('/')
            || !file.ends_with(".json")
        {
            return Err("invalid replay specification".into());
        }
        Ok(Self {
            name: format!("{folder}/{file}"),
            tool: tool.to_owned(),
            args,
            digest: digest.to_owned(),
            measured: None,
        })
    }
    fn declaration(&self) -> String {
        let prefix = if self.tool == "measure" {
            MEASURE
        } else {
            XTASK
        };
        format!(
            "{prefix} {} | cmp - integration/{}",
            self.args.join(" "),
            self.name
        )
    }
    fn source(&self) -> String {
        match self.args[0].as_str() {
            "--original" if self.args.get(1).is_some_and(|v| v == "contacts") => {
                format!("{SOURCE}original/contacts.rs")
            }
            "--original" => format!("{SOURCE}original.rs"),
            "art" => ART.to_owned(),
            _ => format!("{SOURCE}onager/audit/air/certified.rs"),
        }
    }
    fn execute(&self, runners: &Binaries) -> Result<()> {
        let binary = if self.tool == "measure" {
            &runners.measure
        } else {
            &runners.xtask
        };
        let out = Command::new(binary)
            .args(&self.args)
            .current_dir(root())
            .output()?;
        let expected = fs::read(root().join("integration").join(&self.name))?;
        if self.args[0] == "--audit" && self.args.get(1).is_some_and(|id| id != "sh039") {
            if !out.status.success() || sha(&expected) != self.digest {
                return Err(format!(
                    "{}: invalid surface audit {}",
                    self.name,
                    String::from_utf8_lossy(&out.stderr)
                )
                .into());
            }
            legacy::audit(&out.stdout, &expected)?;
            if self.measured.as_ref() != Some(&sha(&out.stdout)) {
                return Err(format!("{}: measured audit bytes changed", self.name).into());
            }
            return Ok(());
        }
        compare(
            &self.name,
            out.status.success(),
            &out.stdout,
            &expected,
            &self.digest,
        )
        .map_err(|e| format!("{e} {}", String::from_utf8_lossy(&out.stderr)).into())
    }
}

fn compare(name: &str, success: bool, actual: &[u8], expected: &[u8], digest: &str) -> Result<()> {
    if !success || expected.is_empty() || actual != expected || sha(actual) != digest {
        return Err(format!("{name} failed or changed bytes").into());
    }
    Ok(())
}

type Work = BTreeMap<String, Vec<Job>>;
fn catalogue(data: &[u8]) -> Result<BTreeMap<String, BTreeMap<String, String>>> {
    let groups: Vec<Group> = serde_json::from_value(parse(data)?)?;
    let mut unique = BTreeSet::new();
    let mut result = BTreeMap::new();
    for group in groups {
        if group.hulls.is_empty() || group.reports.is_empty() {
            return Err("empty replay profile".into());
        }
        for folder in group.hulls {
            let id = folder.get(..5).ok_or("short hull ID")?;
            if !id.starts_with("sh")
                || !id.as_bytes()[2..].iter().all(u8::is_ascii_digit)
                || folder.as_bytes().get(5) != Some(&b'-')
                || folder.contains(['/', '\\'])
                || !unique.insert(id.to_owned())
            {
                return Err(format!("invalid or repeated hull {folder}").into());
            }
            result.insert(folder, group.reports.clone());
        }
    }
    Ok(result)
}

type Hashes = BTreeMap<String, String>;
fn pinned(
    folder: &str,
    criteria: &Value,
    recipes: &BTreeMap<String, String>,
    files: &Hashes,
) -> Result<Vec<Job>> {
    let pins = criteria["replayPins"].as_object().ok_or("no replay pins")?;
    for (name, digest) in pins {
        if files.get(name).map(String::as_str) != Some(string(digest)?) {
            return Err(format!("{folder} unverified pin {name}").into());
        }
    }
    let mut declared = array(&criteria["byteReplay"]["commands"])?
        .iter()
        .map(string)
        .collect::<Result<Vec<_>>>()?;
    declared.retain(|v| {
        v.contains("| cmp")
            || v.contains(" --original ")
            || v.contains(" --air ")
            || v.contains(" -- aperture ")
    });
    let mut jobs = vec![];
    for (file, recipe) in recipes {
        let name = format!("integration/{folder}/{file}");
        let job = Job::new(
            folder,
            file,
            recipe,
            string(&criteria["replayPins"][&name])?,
        )?;
        if !pins.contains_key(&job.source()) {
            return Err(format!("missing producer pin for {name}").into());
        }
        let cmd = job.declaration();
        let slot = declared
            .iter()
            .position(|&s| s == cmd)
            .ok_or_else(|| format!("missing command {cmd}"))?;
        declared.swap_remove(slot);
        jobs.push(job);
    }
    if !declared.is_empty() {
        return Err(format!("{folder}: unexpected replay {declared:?}").into());
    }
    Ok(jobs)
}

fn jobs(files: &Hashes) -> Result<Work> {
    let mut work = Work::new();
    for (folder, recipes) in catalogue(CASES)? {
        let criteria = parse(&fs::read(
            root()
                .join("integration")
                .join(&folder)
                .join("CRITERIA.json"),
        )?)?;
        let jobs = pinned(&folder, &criteria, &recipes, files)?;
        work.insert(folder[..5].into(), jobs);
    }
    if work.len() != 113 || work.values().map(Vec::len).sum::<usize>() != 417 {
        return Err("incomplete replay inventory".into());
    }
    legacy::extend(&mut work, files)?;
    Ok(work)
}

struct Binaries {
    xtask: PathBuf,
    measure: PathBuf,
}
impl Binaries {
    fn new() -> Result<Self> {
        let target = env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| root().join("target"));
        let bin = target.join(format!("release/hull-measure{}", env::consts::EXE_SUFFIX));
        Ok(Self {
            xtask: env::current_exe()?,
            measure: bin.canonicalize()?,
        })
    }
    fn prepare(&self, id: &str, rows: &[Job]) -> Result<()> {
        let args = if matches!(
            id,
            "sh012"
                | "sh013"
                | "sh014"
                | "sh016"
                | "sh018"
                | "sh020"
                | "sh023"
                | "sh037"
                | "sh036"
                | "sh041"
                | "sh038"
                | "sh039"
                | "sh042"
                | "sh043"
                | "sh171"
        ) {
            vec!["early", id, "--check"]
        } else if id == "sh033" {
            vec!["scout", "--check"]
        } else if id == "sh040" {
            vec!["newt", "--check"]
        } else if rows.iter().any(|r| r.args[0] == "--original") {
            vec!["prepare", id, "--check"]
        } else {
            return Ok(());
        };
        let output = Command::new(&self.xtask)
            .args(args)
            .current_dir(root())
            .output()?;
        if !output.status.success() {
            return Err(format!(
                "{id} encoding failed {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        Ok(())
    }
}

fn execute(work: &Work, runners: &Binaries, workers: usize) -> Result<()> {
    if workers == 0 || work.is_empty() || work.values().any(Vec::is_empty) {
        return Err("empty hull replay selection".into());
    }
    let mut queue: Vec<_> = work.iter().collect();
    queue.sort_by_key(|(_, jobs)| std::cmp::Reverse(jobs.len()));
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let mut handles = vec![];
        for _ in 0..workers.min(queue.len()) {
            handles.push(s.spawn(|| -> Result<()> {
                while let Some((id, rows)) = queue.get(next.fetch_add(1, Ordering::Relaxed)) {
                    runners.prepare(id, rows)?;
                    for job in *rows {
                        job.execute(runners)?
                    }
                }
                Ok(())
            }));
        }
        for handle in handles {
            handle.join().map_err(|_| "measurement worker panicked")??;
        }
        Ok(())
    })
}

mod evidence;
mod legacy;
#[cfg(test)]
mod tests;
pub(crate) fn run(args: &[String]) -> Result<()> {
    let start = Instant::now();
    let runners = Binaries::new()?;
    let usable = std::thread::available_parallelism().map_or(1, usize::from);
    let workers = (usable / 2).clamp(1, 8);
    let files = evidence::inventory()?;
    let work = jobs(&files)?;
    evidence::run(args, files, work, &runners, workers)?;
    eprintln!(
        "Hull replay finished in {:.2}s with {workers} workers",
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

fn select(work: &mut Work, flags: &[String]) -> Result<()> {
    match flags {
        [flag, id] if flag == "--hull" => work.retain(|key, _| key == id),
        [flag, i, n] if flag == "--shard" => {
            let (i, n) = (i.parse::<usize>()?, n.parse::<usize>()?);
            if i >= n {
                return Err("invalid replay partition".into());
            }
            let mut k = 0;
            for rows in work.values_mut() {
                rows.retain(|_| {
                    let keep = k % n == i;
                    k += 1;
                    keep
                })
            }
            work.retain(|_, rows| !rows.is_empty())
        }
        [flag] if flag == "--macos" => {
            let native = ["sh036", "sh041", "sh066", "sh105", "sh106"];
            if native.iter().any(|id| !work.contains_key(*id)) {
                return Err("missing native comparison".into());
            }
            work.retain(|key, rows| {
                native.contains(&key.as_str()) || rows.iter().any(|j| j.args[0] == "art")
            })
        }
        _ => return Err("expected --hull shNNN, --macos or --shard INDEX COUNT".into()),
    }
    if work.is_empty() {
        return Err("no selected replay jobs".into());
    }
    Ok(())
}
