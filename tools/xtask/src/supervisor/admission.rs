use super::*;
use std::collections::{BTreeMap, BTreeSet};
const JOBS: [(&str, &str); 5] = [
    ("reuse", "Reuse PR validation"),
    ("docs", "Documentation"),
    ("rust", "Rust (macos-latest)"),
    ("coverage", "Coverage reports"),
    ("sonar", "SonarQube (main)"),
];
const WORKFLOW: u64 = 419431121;
pub(super) struct Job {
    pub run: u64,
    pub attempt: u64,
    pub number: u64,
    pub sha: String,
    pub event: String,
    pub kind: &'static str,
}
pub(super) fn id(v: &Value) -> Result<u64> {
    v.as_u64()
        .filter(|&n| n > 0)
        .ok_or_else(|| "invalid identifier".into())
}
pub(super) fn trusted(r: &Value) -> bool {
    matches!(r["status"].as_str(), Some("queued" | "in_progress"))
        && r["workflow_id"] == WORKFLOW
        && r["path"] == ".github/workflows/ci.yml"
        && r["repository"]["id"] == 1458978069
        && r["head_repository"]["id"] == 1458978069
        && r["actor"]["id"] == 22142777
        && r["triggering_actor"]["id"] == 22142777
        && r["head_sha"].as_str().is_some_and(|s| {
            s.len() == 40
                && s.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
        && (r["event"] == "pull_request" || (r["event"] == "push" && r["head_branch"] == "main"))
}
impl Job {
    pub(super) fn labels(&self) -> BTreeSet<String> {
        let mut label = format!("meridian-{}-{}", self.run, self.attempt);
        if self.kind != "rust" {
            label.push('-');
            label.push_str(self.kind)
        }
        ["self-hosted", "macos", "arm64", "meridian-mbp", &label]
            .into_iter()
            .map(str::to_owned)
            .collect()
    }
    pub(super) fn admits(&self, row: &Value) -> bool {
        row["id"] == self.number
            && row["status"] == "queued"
            && row["head_sha"] == self.sha
            && JOBS
                .iter()
                .any(|&(k, n)| k == self.kind && row["name"] == n)
            && row["labels"].as_array().is_some_and(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or_default().to_lowercase())
                    .collect::<BTreeSet<_>>()
                    == self.labels()
            })
    }
}
pub(super) fn choose(run: &Value, rows: &Value) -> Result<Option<Job>> {
    if !trusted(run) {
        return Ok(None);
    }
    for (kind, name) in JOBS {
        if matches!(kind, "sonar" | "reuse") && run["event"] != "push" {
            continue;
        }
        for row in array(rows)?
            .iter()
            .filter(|r| r["name"] == name && r["status"] == "queued")
        {
            let j = Job {
                run: id(&run["id"])?,
                attempt: id(&run["run_attempt"])?,
                number: id(&row["id"])?,
                sha: string(&run["head_sha"])?.into(),
                event: string(&run["event"])?.into(),
                kind,
            };
            if j.admits(row) {
                return Ok(Some(j));
            }
        }
    }
    Ok(None)
}
pub(super) fn queued(h: &Host) -> Result<Option<Job>> {
    let mut runs = BTreeMap::new();
    for status in ["queued", "in_progress"] {
        let pages = h.api(
            &format!("actions/workflows/{WORKFLOW}/runs?status={status}&per_page=100"),
            "pages",
            None,
        )?;
        for page in array(&pages)? {
            for run in array(&page["workflow_runs"])? {
                runs.insert(id(&run["id"])?, run.clone());
            }
        }
    }
    for (n, r) in runs {
        if trusted(&r) {
            let attempt = id(&r["run_attempt"])?;
            let rows = h.api(
                &format!("actions/runs/{n}/attempts/{attempt}/jobs"),
                "",
                None,
            )?;
            if let Some(j) = choose(&r, &rows["jobs"])? {
                return Ok(Some(j));
            }
        }
    }
    Ok(None)
}
pub(super) fn verify(h: &Host, j: &Job) -> Result<()> {
    h.active()?;
    if h.api("actions/permissions/fork-pr-contributor-approval", "", None)?["approval_policy"]
        != "all_external_contributors"
    {
        return Err("approval required for all external contributors".into());
    }
    let run = h.api(&format!("actions/runs/{}", j.run), "", None)?;
    let row = h.api(&format!("actions/jobs/{}", j.number), "", None)?;
    if !trusted(&run)
        || run["id"] != j.run
        || run["run_attempt"] != j.attempt
        || run["head_sha"] != j.sha
        || run["event"] != j.event
        || !j.admits(&row)
    {
        return Err("job changed before registration".into());
    }
    h.active()
}
