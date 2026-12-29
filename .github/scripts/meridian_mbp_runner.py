#!/usr/bin/env python3
"""Run one approved Meridian macOS job in each disposable Tart clone."""

import argparse
from dataclasses import dataclass
from datetime import datetime
from ipaddress import IPv4Address
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import stat
import subprocess
from tempfile import TemporaryFile
import time


REPO = "stephenlclarke/meridian"
REPO_ID = 1458978069
OWNER_ID = 22142777
WORKFLOW_ID = 419431121
BASE = "meridian-ci-development-base"
TART = str(Path.home() / "Library/Application Support/MeridianCI/tools/tart.app/Contents/MacOS/tart")
TART_SIGNATURE = (
    '=anchor apple generic and identifier "com.github.cirruslabs.tart"'
    ' and certificate leaf[subject.OU] = "9M2P8L4D89"'
)
GUEST_JOB_COMMAND = "/opt/meridian-ci/bin/run-job"
ADMISSION_VERSION = "meridian-admission-v7"
GUEST_BOOT_TIMEOUT = 180
JOB_NAMES = {
    "reuse": "Reuse PR validation",
    "docs": "Documentation",
    "rust": "Rust (macos-latest)",
    "coverage": "Coverage reports",
    "sonar": "SonarQube (main)",
}
MAIN_JOBS = {"reuse", "sonar"}
LABELS = {"self-hosted", "macos", "arm64", "meridian-mbp"}
SERVICE_PATH = "/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
NETWORK = ("out @host", "out @peers", "out 100.64.0.0/10", "out 169.254.0.0/16")


@dataclass(frozen=True)
class Job:
    run: int
    attempt: int
    job_id: int
    revision: str
    event: str
    kind: str

    def __post_init__(self):
        if any(type(value) is not int or value < 1 for value in (self.run, self.attempt, self.job_id)):
            raise RuntimeError("GitHub job identifiers must be positive integers.")
        if not re.fullmatch(r"[0-9a-f]{40}", self.revision) or self.event not in {"pull_request", "push"}:
            raise RuntimeError("The GitHub job revision or event is invalid.")
        if self.kind not in JOB_NAMES or (self.kind in MAIN_JOBS and self.event != "push"):
            raise RuntimeError("The GitHub job is outside the approved development lane.")

    @property
    def label(self):
        label = f"meridian-{self.run}-{self.attempt}"
        return label if self.kind == "rust" else f"{label}-{self.kind}"

    def admits(self, row):
        return (
            row["name"] == JOB_NAMES[self.kind]
            and row["status"] == "queued" and row["head_sha"] == self.revision
            and {label.casefold() for label in row["labels"]} == LABELS | {self.label}
        )


def log(message):
    print(f"{datetime.now().astimezone().isoformat(timespec='seconds')} {message}", flush=True)


def github(path, data=None, paginate=False):
    command = ["/opt/homebrew/bin/gh", "api", f"repos/{REPO}/{path}"]
    if data is not None:
        command += ["--method", "POST", "--input", "-"]
    if paginate:
        command += ["--paginate", "--slurp"]
    output = subprocess.check_output(
        command, input=json.dumps(data) if data is not None else None, text=True, timeout=30,
    )
    return json.loads(output)


def trusted_run(run):
    return (
        run["status"] in {"queued", "in_progress"}
        and run["workflow_id"] == WORKFLOW_ID
        and run["path"] == ".github/workflows/ci.yml"
        and run["repository"]["id"] == REPO_ID
        and (run.get("head_repository") or {}).get("id") == REPO_ID
        and run["actor"]["id"] == run["triggering_actor"]["id"] == OWNER_ID
        and re.fullmatch(r"[0-9a-f]{40}", run["head_sha"])
        and (run["event"] == "pull_request" or (run["event"] == "push" and run["head_branch"] == "main"))
    )


def queued_job():
    runs = {}
    for status in ("queued", "in_progress"):
        for page in github(f"actions/workflows/{WORKFLOW_ID}/runs?status={status}&per_page=100", paginate=True):
            runs.update((run["id"], run) for run in page["workflow_runs"])
    for run in sorted(runs.values(), key=lambda run: run["id"]):
        if not trusted_run(run):
            continue
        jobs = github(f"actions/runs/{run['id']}/attempts/{run['run_attempt']}/jobs")["jobs"]
        # Finish the small documentation job before a long Rust job when both are ready.
        ready = {row["name"]: row for row in jobs if row["status"] == "queued"}
        for kind, name in JOB_NAMES.items():
            if name not in ready or (kind in MAIN_JOBS and run["event"] != "push"):
                continue
            row = ready[name]
            job = Job(run["id"], run["run_attempt"], row["id"], run["head_sha"], run["event"], kind)
            if job.admits(row):
                return job
    return None


def verify_before_registration(job):
    if github("actions/permissions/fork-pr-contributor-approval")["approval_policy"] != "all_external_contributors":
        raise RuntimeError("Require approval for all outside contributors before using the MBP runner.")
    run = github(f"actions/runs/{job.run}")
    row = github(f"actions/jobs/{job.job_id}")
    if not (trusted_run(run) and run["id"] == job.run and run["run_attempt"] == job.attempt
            and run["head_sha"] == job.revision and run["event"] == job.event
            and row["id"] == job.job_id and job.admits(row)):
        raise RuntimeError("The approved macOS job changed before registration.")


def write_state(state, record):
    replacement = state.with_suffix(".tmp")
    replacement.write_text(json.dumps(record))
    replacement.replace(state)


def delete_clone(state):
    if not state.exists():
        return
    record = json.loads(state.read_text())
    name = record["vm"]
    if not re.fullmatch(r"meridian-job-\d+-\d+-[0-9a-f]{8}", name, flags=re.ASCII):
        raise RuntimeError("The saved VM name does not belong to this service.")
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    subprocess.run([TART, "stop", name], timeout=40, **quiet)
    subprocess.run([TART, "delete", name], timeout=30, **quiet)
    vms = json.loads(subprocess.check_output([TART, "list", "--source", "local", "--format", "json"], timeout=30))
    if any(vm["Name"] == name for vm in vms):
        raise RuntimeError(f"Could not delete disposable VM {name}.")
    endpoint = f"actions/runners?name={name}"
    for runner in github(endpoint)["runners"]:
        if runner["name"] != name:
            continue
        subprocess.run(
            ["/opt/homebrew/bin/gh", "api", "--method", "DELETE",
             f"repos/{REPO}/actions/runners/{int(runner['id'])}"], timeout=30, **quiet,
        )
    if any(runner["name"] == name for runner in github(endpoint)["runners"]):
        raise RuntimeError(f"Could not remove GitHub registration for {name}.")
    state.unlink()
    log(f"Deleted disposable VM {name}")


def connect_to_guest(name, vm, job, output):
    command = [TART, "exec", "-i", name, GUEST_JOB_COMMAND,
               str(job.run), str(job.attempt), job.revision, job.event, job.kind]
    deadline = time.monotonic() + GUEST_BOOT_TIMEOUT
    while time.monotonic() < deadline:
        if vm.poll() is not None:
            raise RuntimeError("Tart stopped before the guest became ready.")
        worker = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=output, text=True)
        try:
            while worker.poll() is None and time.monotonic() < deadline:
                version, newline, _ = os.pread(output.fileno(), 128, 0).partition(b"\n")
                if newline:
                    if version != ADMISSION_VERSION.encode("ascii"):
                        raise RuntimeError("Reprovision the macOS base before registering a runner.")
                    return worker
                time.sleep(1)
        except BaseException:
            close_guest(worker)
            raise
        close_guest(worker)
        output.seek(0)
        output.truncate()
        time.sleep(3)
    raise RuntimeError("The disposable macOS guest did not become ready.")


def close_guest(worker):
    try:
        worker.stdin.close()
    finally:
        if worker.poll() is None:
            worker.kill()
            worker.wait(timeout=20)


def wait_for_assignment(worker, job, runner_id):
    deadline = time.monotonic() + 180
    unknown = False
    while time.monotonic() < deadline:
        try:
            row = github(f"actions/jobs/{job.job_id}")
        except (subprocess.SubprocessError, OSError):
            unknown = True
        else:
            assigned = row.get("runner_id")
            if assigned == runner_id:
                return
            if assigned or row["status"] == "completed":
                raise RuntimeError("GitHub did not assign the approved macOS job to its VM.")
            unknown = False
        if worker.poll() is not None:
            raise RuntimeError("The runner exited before GitHub confirmed the assigned macOS job.")
        time.sleep(10)
    if unknown:
        raise RuntimeError("The assignment deadline passed while GitHub job status was unavailable.")
    raise RuntimeError("GitHub did not assign the approved macOS job to its VM.")


def wait_for_completion(worker, job):
    deadline = time.monotonic() + 10800
    while time.monotonic() < deadline:
        try:
            status = worker.wait(timeout=15)
        except subprocess.TimeoutExpired:
            try:
                row = github(f"actions/jobs/{job.job_id}")
            except (subprocess.SubprocessError, OSError):
                continue
            if row["status"] != "completed":
                continue
            try:
                status = worker.wait(timeout=30)
            except subprocess.TimeoutExpired:
                log("GitHub completed the job but the worker did not exit. Removing its VM.")
                return
        if status != 0:
            raise RuntimeError("The macOS runner exited with an error.")
        return
    raise RuntimeError("The macOS runner exceeded its three-hour job deadline.")


def softnet_environment():
    executable = shutil.which("softnet", path=SERVICE_PATH)
    if executable is None:
        raise RuntimeError("Softnet is unavailable on the Meridian service PATH.")
    attributes = Path(executable).stat()
    if attributes.st_uid != 0 or not attributes.st_mode & stat.S_ISUID:
        raise RuntimeError("Install Softnet with root ownership and setuid for unattended use.")
    return os.environ | {"PATH": SERVICE_PATH}


def softnet_block_rules(interface_configuration):
    addresses = {IPv4Address(address) for address in re.findall(r"^\s+inet ([\d.]+)\s", interface_configuration, re.M)}
    return ",".join((*NETWORK, *(f"out {address}/32" for address in sorted(addresses))))


def run_job(state, job):
    verify_before_registration(job)
    environment = softnet_environment()
    block_rules = softnet_block_rules(subprocess.check_output(["/sbin/ifconfig", "-a"], text=True, timeout=15))
    name = f"meridian-job-{job.run}-{job.attempt}-{secrets.token_hex(4)}"
    write_state(state, {"vm": name})
    vm = None
    try:
        subprocess.run([TART, "clone", BASE, name], check=True, timeout=90)
        vm = subprocess.Popen(
            [TART, "run", "--no-graphics", "--no-audio", "--no-usb-accessories", "--no-clipboard",
             "--net-softnet", f"--net-softnet-block={block_rules}", name],
            stdin=subprocess.DEVNULL,
            env=environment,
        )
        with TemporaryFile(mode="w+b") as output:
            worker = connect_to_guest(name, vm, job, output)
            try:
                verify_before_registration(job)
                config = github("actions/runners/generate-jitconfig", {
                    "name": name, "runner_group_id": 1, "labels": sorted(LABELS | {job.label}), "work_folder": "_work",
                })
                log(f"Registered one-job VM {name} for GitHub job {job.job_id}")
                worker.stdin.write(config.pop("encoded_jit_config") + "\n")
                worker.stdin.close()
                wait_for_assignment(worker, job, config["runner"]["id"])
                wait_for_completion(worker, job)
            finally:
                close_guest(worker)
                output.seek(0)
                for line in output:
                    log(line.decode("utf-8", errors="replace").rstrip())
    finally:
        delete_clone(state)
        if vm is not None:
            vm.wait(timeout=40)


def terminate(signum, frame):
    raise KeyboardInterrupt


def main():
    import fcntl

    parser = argparse.ArgumentParser(description=__doc__)
    # The existing LaunchAgent may still pass this argument. It cannot select an executable.
    parser.add_argument("--tart", choices=(TART,), default=TART)
    parser.add_argument("--state-dir", required=True, type=Path)
    arguments = parser.parse_args()
    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", "-R", TART_SIGNATURE, TART],
                   check=True, timeout=20)
    os.umask(0o077)
    arguments.state_dir.mkdir(mode=0o700, exist_ok=True)
    signal.signal(signal.SIGTERM, terminate)
    state = arguments.state_dir / "active.json"
    with (arguments.state_dir / "supervisor.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        while True:
            try:
                delete_clone(state)
                job = queued_job()
                if job:
                    run_job(state, job)
            except (RuntimeError, subprocess.SubprocessError, OSError) as error:
                log(str(error))
            time.sleep(30)


if __name__ == "__main__":
    main()
