"""Select immutable coverage from the successful CI run of a merged PR."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.request import Request, urlopen

from ci_coverage_evidence import process
from coverage_workspace import ROOT, workspace_path


API = "https://api.github.com/repos/stephenlclarke/meridian/"
REPOSITORY_ID = 1458978069
OWNER_ID = 22142777
CHECKS = {"Rust (macos-latest)", "Documentation", "Coverage reports"}


def api(route):
    if not re.fullmatch(
        r"commits/[0-9a-f]{40}/pulls\?per_page=100"
        r"|actions/workflows/ci\.yml/runs\?event=pull_request&head_sha=[0-9a-f]{40}&per_page=100"
        r"|actions/runs/[1-9][0-9]*/(?:jobs|artifacts)\?per_page=100"
        r"|git/commits/[0-9a-f]{40}"
        r"|compare/[0-9a-f]{40}\.\.\.[0-9a-f]{40}",
        route,
    ):
        raise ValueError("Unexpected GitHub evidence API route")
    request = Request(API + route, headers={
        "Accept": "application/vnd.github+json",
        "Authorization": "Bearer " + os.environ["GH_TOKEN"],
    })
    with urlopen(request, timeout=15) as response:
        return json.load(response)


def positive_id(value):
    return type(value) is int and value > 0


def merged_pr(revision):
    for pull in api(f"commits/{revision}/pulls?per_page=100"):
        if (pull["merge_commit_sha"] == revision and pull["merged_at"]
                and pull["base"]["ref"] == "main" and pull["base"]["repo"]["id"] == REPOSITORY_ID
                and (pull["head"]["repo"] or {}).get("id") == REPOSITORY_ID
                and pull["user"]["id"] == OWNER_ID):
            return pull
    return None


def select(revision):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("Expected an exact main commit")
    pull = merged_pr(revision)
    if pull is None:
        return None
    head = pull["head"]["sha"]
    if not re.fullmatch(r"[0-9a-f]{40}", head) or not positive_id(pull["number"]):
        return None
    route = f"actions/workflows/ci.yml/runs?event=pull_request&head_sha={head}&per_page=100"
    runs = (run for run in api(route)["workflow_runs"]
            if run["event"] == "pull_request" and run["head_sha"] == head
            and run["head_branch"] == pull["head"]["ref"] and run["path"] == ".github/workflows/ci.yml"
            and run["repository"]["id"] == REPOSITORY_ID
            and (run["head_repository"] or {}).get("id") == REPOSITORY_ID)
    run = max(runs, key=lambda item: (item["created_at"], item["id"]), default=None)
    if (run is None or run["status"] != "completed" or run["conclusion"] != "success"
            or run["actor"]["id"] != OWNER_ID):
        return None
    run_id = run["id"]
    if not positive_id(run_id):
        return None

    # Only the decimal representation of a validated integer may enter the API path.
    run_path = f"actions/runs/{int(run_id):d}"
    jobs = [job for job in api(f"{run_path}/jobs?per_page=100")["jobs"]
            if job["name"] in CHECKS]
    if (len(jobs) != len(CHECKS) or {job["name"] for job in jobs} != CHECKS
            or any(job["conclusion"] != "success" or job["head_sha"] != head
                   or not job["completed_at"] or job["completed_at"] > pull["merged_at"] for job in jobs)):
        return None
    rust = next(job for job in jobs if job["name"] == "Rust (macos-latest)")
    if not any(step["name"] == "Measure all macOS coverage and record the source"
               and step["conclusion"] == "success" for step in rust["steps"]):
        return None

    # Partial retries can change the reported attempt for a carried-forward job.
    # Match the upload to the actual execution window of the successful Rust job.
    artifacts = api(f"{run_path}/artifacts?per_page=100")["artifacts"]
    evidence = [artifact for artifact in artifacts
                if re.fullmatch(r"coverage-reports-[1-9][0-9]*", artifact["name"])
                and not artifact["expired"] and positive_id(artifact["id"])
                and artifact["workflow_run"]["id"] == run_id
                and artifact["workflow_run"]["head_sha"] == head
                and rust["started_at"] <= artifact["created_at"] <= rust["completed_at"]]
    if len(evidence) != 1:
        return None
    return {"run": run_id, "artifact": evidence[0]["id"], "pull_request": pull["number"], "head": head}


def authenticate(revision, head, pull_request, root):
    if not head or not re.fullmatch(r"[0-9a-f]{40}", head) or not positive_id(pull_request):
        raise ValueError("Expected an exact PR head and number")
    receipt = workspace_path("coverage/ci-evidence.json", root)
    tested = json.loads(receipt.read_text(encoding="utf-8")).get("revision")
    if not isinstance(tested, str) or not re.fullmatch(r"[0-9a-f]{40}", tested):
        raise ValueError("Missing exact tested PR commit")
    parent, tree = subprocess.check_output(
        ["git", "rev-parse", "HEAD^1", "HEAD^{tree}"], cwd=root, text=True,
    ).splitlines()
    merge = api(f"git/commits/{tested}")
    parents = [item["sha"] for item in merge["parents"]]
    # GitHub's PR test merge can have a different SHA from the final squash.
    if (merge["sha"] != tested or merge["verification"]["verified"] is not True
            or merge["committer"]["email"] != "noreply@github.com"
            or merge["tree"]["sha"] != tree or len(parents) != 2 or parents[1] != head):
        raise ValueError("GitHub's tested PR merge commit does not match main")
    base = parents[0]
    if base != parent and (not re.fullmatch(r"[0-9a-f]{40}", base)
                           or api(f"compare/{base}...{parent}")["status"] not in {"ahead", "identical"}):
        raise ValueError("GitHub's tested PR merge commit does not match main")
    process("verify", revision, root, pull_request=pull_request, source_revision=tested)
    return {"source_revision": tested}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("select", "authenticate"))
    parser.add_argument("--head")
    parser.add_argument("--pull-request", type=int)
    args = parser.parse_args()
    revision = os.environ["GITHUB_SHA"]
    if args.mode == "authenticate":
        evidence = authenticate(revision, args.head, args.pull_request, ROOT)
    else:
        try:
            evidence = select(revision)
        except (OSError, KeyError, TypeError, ValueError):
            evidence = None
    if evidence is None:
        print("No eligible PR coverage is available. Main will run the normal checks.")
        return
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        for key, value in evidence.items():
            output.write(f"{key}={value}\n")


if __name__ == "__main__":
    main()
