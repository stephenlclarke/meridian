use super::*;
pub(super) const MAIN: &[&str] = &[
    "Rust (macos-latest)",
    "Documentation",
    "Coverage reports",
    "SonarQube (main)",
];
pub(super) const REUSED: &[&str] = &["Reuse PR validation", "SonarQube (main)"];
pub(super) const RELEASE: &[&str] = &[
    "Verify release source",
    "Windows Rust",
    "Windows tooling",
    "Linux Rust and native coverage / Native renderer coverage",
    "Release platform coverage",
];
const RECEIPT: &str = "Reuse release platform coverage";
pub(super) const ALT: &[&str] = &["Verify release source", RECEIPT];

pub(super) fn latest<'a>(runs: &'a Value, branch: &str, sha: Option<&str>) -> Option<&'a Value> {
    let main = branch == "main";
    runs["workflow_runs"]
        .as_array()?
        .iter()
        .filter(|r| {
            r["head_branch"] == branch
                && sha.is_none_or(|s| r["head_sha"] == s)
                && (r["event"] == "push" || main && r["event"] == "workflow_dispatch")
        })
        .max_by_key(|r| {
            let created = r["created_at"].as_str().unwrap_or_default();
            (
                if main {
                    r["run_started_at"].as_str().unwrap_or(created)
                } else {
                    created
                },
                r["id"].as_u64(),
                r["run_attempt"].as_u64(),
            )
        })
}
// A partial rerun inherits only jobs which were not scheduled again.
pub(super) fn qualify(
    run: &Value,
    primary: &[&str],
    alt: &[&str],
    mut fetch: impl FnMut(usize) -> Result<Value>,
) -> Result<BTreeMap<String, usize>> {
    require(
        run["status"] == "completed" && run["conclusion"] == "success",
        "latest CI run has not passed",
    )?;
    let mut routes = vec![primary];
    if !alt.is_empty() {
        routes.push(alt)
    }
    let mut results = BTreeMap::new();
    for attempt in (1..=number(&run["run_attempt"])?).rev() {
        let page = fetch(attempt)?;
        let jobs = array(&page["jobs"])?;
        require(
            page["total_count"]
                .as_u64()
                .is_none_or(|n| n == jobs.len() as u64),
            "incomplete jobs list",
        )?;
        let mut seen = BTreeSet::new();
        for job in jobs {
            let name = string(&job["name"])?;
            if !primary.contains(&name) && !alt.contains(&name) {
                continue;
            }
            require(seen.insert(name), "duplicate workflow job")?;
            if results.contains_key(name) {
                continue;
            }
            let status = &job["conclusion"];
            require(
                status == "success" || status == "skipped",
                "required workflow job failed",
            )?;
            results.insert(
                name.to_owned(),
                if status == "success" { attempt } else { 0 },
            );
        }
        for route in &routes {
            if route
                .iter()
                .all(|&n| results.get(n).is_some_and(|&a| a > 0))
            {
                return Ok(route.iter().map(|&n| (n.to_owned(), results[n])).collect());
            }
        }
        if routes
            .iter()
            .all(|route| route.iter().any(|&n| results.get(n) == Some(&0)))
        {
            break;
        }
    }
    Err("required jobs missing or skipped".into())
}
fn verify(run: &Value, primary: &[&str], alt: &[&str]) -> Result<BTreeMap<String, usize>> {
    let id = number(&run["id"])?;
    qualify(run, primary, alt, |a| {
        api(&format!("actions/runs/{id}/attempts/{a}/jobs?per_page=100"))
    })
}
pub fn main_ci(sha: &str) -> Result<()> {
    let runs = api(&format!(
        "actions/workflows/ci.yml/runs?branch=main&head_sha={sha}&per_page=100"
    ))?;
    verify(
        latest(&runs, "main", Some(sha)).ok_or("missing main CI")?,
        MAIN,
        REUSED,
    )?;
    Ok(())
}
pub fn tip(sha: &str, ch: &str) -> Result<()> {
    require(
        api(&format!("branches/{}", channel(ch)?))?["commit"]["sha"] == sha,
        "release branch moved",
    )
}
fn push(ch: &str, sha: Option<&str>) -> Result<Option<Value>> {
    let filter = sha.map(|s| format!("&head_sha={s}")).unwrap_or_default();
    let runs = api(&format!(
        "actions/workflows/release.yml/runs?branch={ch}{filter}&event=push&per_page=100"
    ))?;
    Ok(latest(&runs, ch, sha).cloned())
}
pub fn provider(sha: &str, ch: &str) -> Result<Option<(usize, usize)>> {
    let other = if ch == "preview" { "stable" } else { "preview" };
    let Some(run) = push(other, Some(sha))? else {
        return Ok(None);
    };
    if run["path"] != ".github/workflows/release.yml" || verify(&run, RELEASE, &[]).is_err() {
        return Ok(None);
    }
    let id = number(&run["id"])?;
    let name = format!("release-platform-coverage-{}", number(&run["run_attempt"])?);
    let page = api(&format!("actions/runs/{id}/artifacts?per_page=100"))?;
    let mut matches = array(&page["artifacts"])?
        .iter()
        .filter(|a| a["name"] == name && a["expired"] == false);
    let Some(a) = matches.next() else {
        return Ok(None);
    };
    require(matches.next().is_none(), "duplicate native evidence")?;
    Ok(Some((id, number(&a["id"])?)))
}
pub fn promotion(sha: &str, ch: &str) -> Result<()> {
    tip(sha, ch)?;
    let run = push(ch, None)?.ok_or("no promotion")?;
    require(run["head_sha"] == sha, "promotion was superseded")?;
    if let Some(attempt) = verify(&run, RELEASE, ALT)?.get(RECEIPT) {
        let dir = tempfile::tempdir()?;
        gh(&[
            "run",
            "download",
            &number(&run["id"])?.to_string(),
            "--repo",
            REPO,
            "--name",
            &format!("release-native-reuse-{attempt}"),
            "--dir",
            text(dir.path())?,
        ])?;
        let data = parse(&read(&dir.path().join("native-reuse.json"), 4096)?)?;
        require(
            data["revision"] == sha
                && provider(sha, ch)? == Some((number(&data["run"])?, number(&data["artifact"])?)),
            "release evidence changed",
        )?;
    }
    Ok(())
}
