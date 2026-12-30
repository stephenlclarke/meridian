use super::*;
use std::process::Stdio;
const REPO: u64 = 1458978069;
const OWNER: u64 = 22142777;
const CHECKS: [&str; 3] = ["Rust (macos-latest)", "Documentation", "Coverage reports"];
const STEP: &str = "Measure all macOS coverage and record the source";
// Route components have fixed shapes. Never interpolate remote text in the
// destination, process arguments or Actions outputs before checking its type.
#[derive(Clone, Debug)]
pub enum Route<'a> {
    Pulls(&'a str),
    Runs(&'a str, bool),
    Jobs(u64),
    Artifacts(u64),
    Commit(&'a str),
    Compare(&'a str, &'a str),
}
use Route::*;
impl Route<'_> {
    pub fn path(self) -> Result<String> {
        Ok(match self {
            Pulls(s) if sha(s) => format!("commits/{s}/pulls?per_page=100"),
            Runs(s, base) if sha(s) => format!(
                "actions/workflows/ci.yml/runs?event={}&head_sha={s}&per_page=100",
                if base { "push" } else { "pull_request" }
            ),
            Jobs(n) if n > 0 => format!("actions/runs/{n}/jobs?per_page=100"),
            Artifacts(n) if n > 0 => format!("actions/runs/{n}/artifacts?per_page=100"),
            Commit(s) if sha(s) => format!("git/commits/{s}"),
            Compare(a, b) if sha(a) && sha(b) => format!("compare/{a}...{b}"),
            _ => return Err("invalid GitHub route".into()),
        })
    }
}
pub fn api(route: Route<'_>) -> Result<Value> {
    let url = format!(
        "https://api.github.com/repos/stephenlclarke/meridian/{}",
        route.path()?
    );
    let token = env::var("GH_TOKEN")?;
    if token.is_empty() || token.contains(['\r', '\n']) {
        return Err("invalid token".into());
    }
    let mut cmd = Command::new("curl")
        .env_remove("GH_TOKEN")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "@-",
            &url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    writeln!(
        cmd.stdin.take().ok_or("missing stdin")?,
        "Authorization: Bearer {token}"
    )?;
    let response = cmd.wait_with_output()?;
    if !response.status.success() {
        return Err("GitHub evidence unavailable".into());
    }
    Ok(serde_json::from_slice(&response.stdout)?)
}
fn id(v: &Value) -> Result<u64> {
    v.as_u64()
        .filter(|&n| n > 0)
        .ok_or_else(|| "invalid identifier".into())
}
fn text(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing string".into())
}
fn rows(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| "missing rows".into())
}
pub fn select(
    rev: &str,
    base: bool,
    mut query: impl FnMut(Route<'_>) -> Result<Value>,
) -> Result<Value> {
    if !sha(rev) {
        return Err("expected exact commit".into());
    }
    let pulls = if base {
        Value::Null
    } else {
        query(Pulls(rev))?
    };
    let (head, branch, event, merged, pr) = if base {
        (rev, "main", "push", "", 0)
    } else {
        let p = rows(&pulls)?
            .iter()
            .find(|p| {
                p["merge_commit_sha"] == rev
                    && text(&p["merged_at"]).is_ok()
                    && p["base"]["ref"] == "main"
                    && p["base"]["repo"]["id"] == REPO
                    && p["head"]["repo"]["id"] == REPO
                    && p["user"]["id"] == OWNER
            })
            .ok_or("unlinked commit")?;
        (
            text(&p["head"]["sha"])?,
            text(&p["head"]["ref"])?,
            "pull_request",
            text(&p["merged_at"])?,
            id(&p["number"])?,
        )
    };
    if !sha(head) {
        return Err("invalid head".into());
    }
    let data = query(Runs(head, base))?;
    let mut candidates = Vec::new();
    for r in rows(&data["workflow_runs"])? {
        if r["event"] == event
            && r["head_sha"] == head
            && r["head_branch"] == branch
            && r["path"] == ".github/workflows/ci.yml"
            && r["repository"]["id"] == REPO
            && r["head_repository"]["id"] == REPO
        {
            candidates.push((text(&r["created_at"])?, id(&r["id"])?, r));
        }
    }
    let (_, run, r) = candidates
        .into_iter()
        .max_by_key(|&(at, n, _)| (at, n))
        .ok_or("no matching run")?;
    if r["status"] != "completed" || r["conclusion"] != "success" {
        return Err("latest run incomplete".into());
    }
    if base {
        return Ok(json!({"run":run,"attempt":id(&r["run_attempt"])?}));
    }
    if r["actor"]["id"] != OWNER {
        return Err("unexpected actor".into());
    }
    let data = query(Jobs(run))?;
    let jobs = rows(&data["jobs"])?;
    let mut window = None;
    for name in CHECKS {
        let mut found = jobs.iter().filter(|j| j["name"] == name);
        let job = found.next().ok_or("missing check")?;
        let end = text(&job["completed_at"])?;
        if found.next().is_some()
            || job["conclusion"] != "success"
            || job["head_sha"] != head
            || end > merged
        {
            return Err("ineligible check".into());
        }
        if name == CHECKS[0] {
            if !rows(&job["steps"])?
                .iter()
                .any(|s| s["name"] == STEP && s["conclusion"] == "success")
            {
                return Err("missing measurement".into());
            }
            window = Some((text(&job["started_at"])?, end));
        }
    }
    let (start, end) = window.ok_or("no measurement interval")?;
    let data = query(Artifacts(run))?;
    let mut ids = Vec::new();
    for a in rows(&data["artifacts"])? {
        if text(&a["name"])?
            .strip_prefix("coverage-reports-")
            .is_some_and(|s| {
                !s.is_empty() && !s.starts_with('0') && s.bytes().all(|x| x.is_ascii_digit())
            })
            && a["expired"] == false
            && a["workflow_run"]["id"] == run
            && a["workflow_run"]["head_sha"] == head
            && (start..=end).contains(&text(&a["created_at"])?)
        {
            ids.push(id(&a["id"])?);
        }
    }
    let [artifact] = ids.as_slice() else {
        return Err("ambiguous or missing evidence".into());
    };
    Ok(json!({"run":run,"artifact":artifact,"pull_request":pr,"head":head}))
}
pub fn authenticate(
    root: &Path,
    rev: &str,
    head: &str,
    pr: u64,
    mut query: impl FnMut(Route<'_>) -> Result<Value>,
) -> Result<Value> {
    let data = receipt(root)?;
    let tested = text(&data["revision"])?;
    if !sha(head) || !sha(tested) || pr == 0 {
        return Err("missing PR identity".into());
    }
    let parent = git(root, "HEAD^1")?;
    let merge = query(Commit(tested))?;
    let parents = rows(&merge["parents"])?;
    if merge["sha"] != tested
        || merge["verification"]["verified"] != true
        || merge["committer"]["email"] != "noreply@github.com"
        || merge["tree"]["sha"] != git(root, "HEAD^{tree}")?
        || parents.len() != 2
        || parents[1]["sha"] != head
    {
        return Err("unverified test merge".into());
    }
    let base = text(&parents[0]["sha"])?;
    if !sha(base)
        || base != parent
            && !matches!(
                query(Compare(base, &parent))?["status"].as_str(),
                Some("ahead" | "identical")
            )
    {
        return Err("wrong merge base".into());
    }
    process(root, "verify", rev, pr, tested)?;
    Ok(json!({"source_revision":tested}))
}
