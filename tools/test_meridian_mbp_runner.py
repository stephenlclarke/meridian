"""Check the MacBook supervisor's admission boundary without registering a runner."""

from copy import deepcopy
from dataclasses import replace
import importlib.util
import json
from pathlib import Path
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, call, patch


entry = Path(__file__).resolve().parents[1] / ".github/scripts/meridian_mbp_runner.py"
spec = importlib.util.spec_from_file_location("meridian_mbp_runner", entry)
runner = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = runner
spec.loader.exec_module(runner)


class MacBookRunnerAdmissionTests(unittest.TestCase):
    def setUp(self):
        self.run = {
            "id": 10,
            "run_attempt": 2,
            "status": "in_progress",
            "workflow_id": runner.WORKFLOW_ID,
            "path": ".github/workflows/ci.yml",
            "repository": {"id": runner.REPO_ID},
            "head_repository": {"id": runner.REPO_ID},
            "actor": {"id": runner.OWNER_ID},
            "triggering_actor": {"id": runner.OWNER_ID},
            "head_sha": "a" * 40,
            "head_branch": "ci/owner-change",
            "event": "pull_request",
        }
        self.job = {
            "id": 30,
            "name": runner.JOB_NAMES["rust"],
            "head_sha": self.run["head_sha"],
            "status": "queued",
            "labels": ["self-hosted", "macOS", "ARM64", "meridian-mbp", "meridian-10-2"],
        }

    def test_accepts_only_an_owner_run_of_meridian_ci(self):
        self.assertTrue(runner.trusted_run(self.run))
        for fields in (
            {"head_repository": {"id": 9}},
            {"actor": {"id": 9}},
            {"triggering_actor": {"id": 9}},
            {"workflow_id": 9},
            {"path": ".github/workflows/other.yml"},
            {"event": "pull_request_target"},
            {"event": "push"},
            {"status": "completed"},
        ):
            with self.subTest(fields=fields):
                self.assertFalse(runner.trusted_run(self.run | fields))
        self.assertTrue(runner.trusted_run(self.run | {"event": "push", "head_branch": "main"}))

    def test_queue_requires_the_current_attempt_label(self):
        pages = [[], [{"workflow_runs": []}, {"workflow_runs": [self.run]}]]
        with patch.object(runner, "github", side_effect=[*pages, {"jobs": [self.job]}]) as api:
            self.assertEqual(runner.queued_job(), runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust"))
            self.assertIn("status=in_progress", api.call_args_list[1].args[0])
            self.assertTrue(api.call_args_list[1].kwargs["paginate"])
        old_attempt = deepcopy(self.job)
        old_attempt["labels"][-1] = "meridian-10-1"
        with patch.object(runner, "github", side_effect=[*pages, {"jobs": [old_attempt]}]):
            self.assertIsNone(runner.queued_job())

    def test_rejects_invalid_job_metadata(self):
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        for fields in ({"run": 0}, {"attempt": "2"}, {"job_id": True},
                       {"revision": "a" * 39}, {"event": "workflow_dispatch"},
                       {"kind": "release"}, {"kind": "sonar"}, {"kind": "reuse"}):
            with self.subTest(fields=fields), self.assertRaises(RuntimeError):
                replace(selected, **fields)

    def test_pick_docs_before_rust_and_require_a_job_specific_label(self):
        docs = self.job | {"name": runner.JOB_NAMES["docs"], "id": 31,
                           "labels": [*self.job["labels"][:-1], "meridian-10-2-docs"]}
        pages = [[], [{"workflow_runs": [self.run]}]]
        with patch.object(runner, "github", side_effect=[*pages, {"jobs": [self.job, docs]}]):
            self.assertEqual(runner.queued_job(), runner.Job(10, 2, 31, "a" * 40, "pull_request", "docs"))
        for label in ("meridian-10-2", "meridian-10-2-coverage", "meridian-10-1-docs"):
            with self.subTest(label=label), patch.object(runner, "github", side_effect=[*pages, {"jobs": [
                docs | {"labels": [*docs["labels"][:-1], label]},
            ]}]):
                self.assertIsNone(runner.queued_job())

    def test_choose_main_only_jobs_only_for_main_push(self):
        main = self.run | {"event": "push", "head_branch": "main"}
        for kind in ("reuse", "sonar"):
            row = self.job | {"name": runner.JOB_NAMES[kind],
                              "labels": [*self.job["labels"][:-1], f"meridian-10-2-{kind}"]}
            with self.subTest(kind=kind), patch.object(runner, "github", side_effect=[
                [], [{"workflow_runs": [main]}], {"jobs": [row]},
            ]):
                self.assertEqual(runner.queued_job(), runner.Job(10, 2, 30, "a" * 40, "push", kind))
            with patch.object(runner, "github", side_effect=[
                [], [{"workflow_runs": [self.run]}], {"jobs": [row]},
            ]):
                self.assertIsNone(runner.queued_job())

    def test_github_uses_the_fixed_client_and_supplies_registration_json_on_stdin(self):
        with patch.object(runner.subprocess, "check_output", return_value='{"value": 1}') as command:
            self.assertEqual(runner.github("actions/runners", paginate=True), {"value": 1})
            command.assert_called_once_with(
                ["/opt/homebrew/bin/gh", "api", f"repos/{runner.REPO}/actions/runners", "--paginate", "--slurp"],
                input=None, text=True, timeout=30,
            )
            command.reset_mock()
            data = {"name": "meridian-job-10-2-1234abcd"}
            runner.github("actions/runners/generate-jitconfig", data)
            command.assert_called_once_with(
                ["/opt/homebrew/bin/gh", "api", f"repos/{runner.REPO}/actions/runners/generate-jitconfig",
                 "--method", "POST", "--input", "-"],
                input=json.dumps(data), text=True, timeout=30,
            )

    def test_registration_rejects_weaker_approval_or_a_changed_job(self):
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        with patch.object(runner, "github", return_value={"approval_policy": "first_time_contributors"}) as api:
            with self.assertRaisesRegex(RuntimeError, "all outside contributors"):
                runner.verify_before_registration(selected)
            api.assert_called_once_with("actions/permissions/fork-pr-contributor-approval")
        approval = {"approval_policy": "all_external_contributors"}
        for job in (self.job | {"status": "in_progress"}, self.job | {"head_sha": "b" * 40},
                    self.job | {"id": 31}, self.job | {"name": runner.JOB_NAMES["docs"]}):
            with self.subTest(job=job), patch.object(runner, "github", side_effect=[approval, self.run, job]):
                with self.assertRaisesRegex(RuntimeError, "job changed"):
                    runner.verify_before_registration(selected)
        with patch.object(runner, "github", side_effect=[approval, self.run, self.job]):
            runner.verify_before_registration(selected)

    def test_retries_assignment_and_rejects_another_runner(self):
        worker = Mock()
        worker.poll.return_value = None
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        timeout = subprocess.TimeoutExpired("gh", 30)
        with (patch.object(runner, "github", side_effect=[timeout, {"runner_id": 22}]),
              patch.object(runner.time, "sleep")):
            runner.wait_for_assignment(worker, selected, 22)
        with patch.object(runner, "github", return_value={"runner_id": 23}):
            with self.assertRaisesRegex(RuntimeError, "did not assign"):
                runner.wait_for_assignment(worker, selected, 22)
        with (patch.object(runner, "github", side_effect=timeout),
              patch.object(runner.time, "sleep"),
              patch.object(runner.time, "monotonic", side_effect=[0, 1, 180])):
            with self.assertRaisesRegex(RuntimeError, "deadline passed"):
                runner.wait_for_assignment(worker, selected, 22)

    def test_requires_the_current_guest_admission_version(self):
        vm = Mock()
        vm.poll.return_value = None
        with (patch.object(runner.subprocess, "run"),
              patch.object(runner.subprocess, "check_output", side_effect=["v1\n", runner.ADMISSION_VERSION + "\n"])):
            with self.assertRaisesRegex(RuntimeError, "Reprovision"):
                runner.wait_for_guest("meridian-job", vm)
            runner.wait_for_guest("meridian-job", vm)

    def test_waits_for_the_guest_service_before_preparation(self):
        vm = Mock()
        vm.poll.return_value = None
        starting = subprocess.TimeoutExpired(runner.TART, 10)
        with (patch.object(runner.subprocess, "run", side_effect=[starting, None]) as probe,
              patch.object(runner.subprocess, "check_output", return_value=runner.ADMISSION_VERSION) as prepare,
              patch.object(runner.time, "sleep") as delay):
            name = "meridian-job-10-2-1234abcd"
            timeline = Mock()
            for label, operation in (("probe", probe), ("delay", delay), ("prepare", prepare)):
                timeline.attach_mock(operation, label)
            runner.wait_for_guest(name, vm)
            probe_call = call.probe(
                [runner.TART, "exec", name, "/bin/test", "-x", runner.GUEST_JOB_COMMAND],
                timeout=10, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            )
            self.assertEqual(timeline.mock_calls, [
                probe_call, call.delay(5), probe_call,
                call.prepare([runner.TART, "exec", name, runner.GUEST_JOB_COMMAND, "--prepare"],
                             timeout=runner.GUEST_PREPARE_TIMEOUT, text=True, stderr=subprocess.DEVNULL),
            ])
            vm.poll.return_value = 1
            probe.reset_mock()
            prepare.reset_mock()
            with self.assertRaisesRegex(RuntimeError, "before the guest became ready"):
                runner.wait_for_guest("meridian-job-10-2-1234abcd", vm)
            probe.assert_not_called()
            prepare.assert_not_called()

    def test_retries_guest_preparation_before_discarding_the_clone(self):
        vm = Mock()
        vm.poll.return_value = None
        booting = subprocess.CalledProcessError(1, runner.GUEST_JOB_COMMAND)
        with (patch.object(runner.subprocess, "run"), patch.object(runner.time, "sleep"),
              patch.object(runner.subprocess, "check_output", side_effect=[
                  booting, runner.ADMISSION_VERSION + "\n",
              ]) as prepare):
            runner.wait_for_guest("meridian-job", vm)
            self.assertEqual(prepare.call_count, 2)
            prepare.reset_mock()
            prepare.side_effect = booting
            with self.assertRaisesRegex(RuntimeError, "Reprovision"):
                runner.wait_for_guest("meridian-job", vm)
            self.assertEqual(prepare.call_count, 3)

    def test_allows_only_a_short_exit_grace_after_cancellation(self):
        worker = Mock()
        worker.wait.side_effect = subprocess.TimeoutExpired("tart", 15)
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        with patch.object(runner, "github", return_value={"status": "completed", "conclusion": "cancelled"}):
            runner.wait_for_completion(worker, selected)
        self.assertEqual([call.kwargs["timeout"] for call in worker.wait.call_args_list], [15, 30])
        worker.wait.side_effect = [subprocess.TimeoutExpired("tart", 15), 1]
        with patch.object(runner, "github", return_value={"status": "completed"}):
            with self.assertRaisesRegex(RuntimeError, "runner exited with an error"):
                runner.wait_for_completion(worker, selected)

    def test_cleanup_recovers_registration_by_exact_name(self):
        name = "meridian-job-10-2-1234abcd"
        registry = [{"name": name, "id": 22}, {"name": "another-runner", "id": 23}]
        with TemporaryDirectory() as directory:
            state = Path(directory) / "active.json"
            runner.write_state(state, {"vm": name})
            registries = iter((registry, registry[1:]))

            def list_registered(_endpoint):
                self.assertTrue(state.exists())
                return {"runners": next(registries)}

            with (patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.subprocess, "check_output", return_value=b"[]") as inspect,
                  patch.object(runner, "github", side_effect=list_registered) as api):
                timeline = Mock()
                for label, operation in (("command", command), ("inspect", inspect), ("api", api)):
                    timeline.attach_mock(operation, label)
                quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
                runner.delete_clone(state)
                self.assertEqual(timeline.mock_calls, [
                    call.command([runner.TART, "stop", name], timeout=40, **quiet),
                    call.command([runner.TART, "delete", name], timeout=30, **quiet),
                    call.inspect([runner.TART, "list", "--source", "local", "--format", "json"], timeout=30),
                    call.api(f"actions/runners?name={name}"),
                    call.command(["/opt/homebrew/bin/gh", "api", "--method", "DELETE",
                                  f"repos/{runner.REPO}/actions/runners/22"], timeout=30, **quiet),
                    call.api(f"actions/runners?name={name}"),
                ])
            self.assertFalse(state.exists())

    def test_cleanup_rejects_an_unowned_vm_before_using_external_commands(self):
        with TemporaryDirectory() as directory:
            state = Path(directory) / "active.json"
            with (patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.subprocess, "check_output") as inspect):
                runner.delete_clone(state)
                runner.write_state(state, {"vm": runner.BASE})
                with self.assertRaisesRegex(RuntimeError, "does not belong"):
                    runner.delete_clone(state)
                command.assert_not_called()
                inspect.assert_not_called()
            self.assertTrue(state.exists())

    def test_cleanup_retains_the_recovery_record_when_the_vm_still_exists(self):
        name = "meridian-job-10-2-1234abcd"
        with TemporaryDirectory() as directory:
            state = Path(directory) / "active.json"
            runner.write_state(state, {"vm": name})
            with (patch.object(runner.subprocess, "run"),
                  patch.object(runner.subprocess, "check_output", return_value=json.dumps([{"Name": name}])),
                  patch.object(runner, "github") as api):
                with self.assertRaisesRegex(RuntimeError, "Could not delete"):
                    runner.delete_clone(state)
                api.assert_not_called()
            self.assertTrue(state.exists())

    def test_passes_only_one_job_registration_to_the_guest_over_stdin(self):
        job = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        worker = Mock()
        worker.poll.side_effect = [0, None]
        name = "meridian-job-10-2-1234abcd"
        with (patch.object(runner.subprocess, "Popen", return_value=worker) as process,
              patch.object(runner, "wait_for_assignment", side_effect=[None, RuntimeError("wrong job")]) as assign,
              patch.object(runner, "wait_for_completion") as finish):
            runner.listen(name, job, 22, "test-registration")
            process.assert_called_once_with(
                [runner.TART, "exec", "-i", name, runner.GUEST_JOB_COMMAND, "10", "2", job.revision, job.event, job.kind],
                stdin=subprocess.PIPE, text=True,
            )
            worker.stdin.write.assert_called_once_with("test-registration\n")
            worker.stdin.close.assert_called_once_with()
            assign.assert_called_once_with(worker, job, 22)
            finish.assert_called_once_with(worker, job)
            with self.assertRaisesRegex(RuntimeError, "wrong job"):
                runner.listen(name, job, 22, "test-registration")
            worker.kill.assert_called_once_with()
            worker.wait.assert_called_once_with(timeout=20)
            finish.assert_called_once_with(worker, job)

    def test_disposable_clone_is_rechecked_before_registration_and_always_cleaned(self):
        job = runner.Job(10, 2, 30, "a" * 40, "pull_request", "rust")
        name = "meridian-job-10-2-1234abcd"
        worker = Mock()
        with TemporaryDirectory() as directory:
            state = Path(directory) / "active.json"
            with (patch.object(runner, "verify_before_registration") as verify,
                  patch.object(runner, "softnet_environment", return_value={"PATH": runner.SERVICE_PATH}),
                  patch.object(runner.subprocess, "check_output", return_value="en0:\n inet 203.0.113.5 netmask 0xff\n"),
                  patch.object(runner.secrets, "token_hex", return_value="1234abcd"),
                  patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.subprocess, "Popen", return_value=worker) as start,
                  patch.object(runner, "wait_for_guest") as prepare,
                  patch.object(runner, "github", return_value={
                      "runner": {"id": 22}, "encoded_jit_config": "test-registration",
                  }) as register,
                  patch.object(runner, "listen", side_effect=RuntimeError("registration no longer current")) as listen,
                  patch.object(runner, "delete_clone") as cleanup):
                timeline = Mock()
                for name_in_timeline, operation in (
                    ("verify", verify), ("clone", command), ("start", start), ("prepare", prepare),
                    ("register", register), ("listen", listen), ("cleanup", cleanup), ("wait", worker.wait),
                ):
                    timeline.attach_mock(operation, name_in_timeline)
                clone = [runner.TART, "clone", runner.BASE, name]
                arguments = [
                    runner.TART, "run", "--no-graphics", "--no-audio", "--no-usb-accessories", "--no-clipboard",
                    "--net-softnet", "--net-softnet-block=out @host,out @peers,out 100.64.0.0/10,"
                    "out 169.254.0.0/16,out 203.0.113.5/32",
                    name,
                ]
                launch = [
                    call.verify(job),
                    call.clone(clone, check=True, timeout=90),
                    call.start(arguments, stdin=subprocess.DEVNULL, env={"PATH": runner.SERVICE_PATH}),
                    call.prepare(name, worker),
                ]
                close = [call.cleanup(state), call.wait(timeout=40)]
                config = {
                    "name": name, "runner_group_id": 1, "labels": sorted(runner.LABELS | {job.label}),
                    "work_folder": "_work",
                }
                with self.assertRaisesRegex(RuntimeError, "no longer current"):
                    runner.run_job(state, job)
                self.assertEqual(json.loads(state.read_text()), {"vm": name})
                self.assertEqual(timeline.mock_calls, [
                    *launch,
                    call.verify(job),
                    call.register("actions/runners/generate-jitconfig", config),
                    call.listen(name, job, 22, "test-registration"),
                    *close,
                ])
                timeline.reset_mock()
                verify.side_effect = [None, RuntimeError("approval changed during startup")]
                with self.assertRaisesRegex(RuntimeError, "approval changed"):
                    runner.run_job(state, job)
                self.assertEqual(timeline.mock_calls, [*launch, call.verify(job), *close])
                timeline.reset_mock()
                verify.side_effect = None
                prepare.side_effect = RuntimeError("guest preparation failed")
                with self.assertRaisesRegex(RuntimeError, "guest preparation failed"):
                    runner.run_job(state, job)
                self.assertEqual(timeline.mock_calls, [*launch, *close])

    def test_requires_root_owned_setuid_softnet(self):
        with patch.object(runner.shutil, "which", return_value=None):
            with self.assertRaisesRegex(RuntimeError, "unavailable"):
                runner.softnet_environment()
        with (patch.object(runner.shutil, "which", return_value="/usr/local/bin/softnet"),
              patch.object(runner.Path, "stat", side_effect=[
                  SimpleNamespace(st_uid=0, st_mode=0o755),
                  SimpleNamespace(st_uid=0, st_mode=stat.S_ISUID | 0o755),
              ])):
            with self.assertRaisesRegex(RuntimeError, "root ownership"):
                runner.softnet_environment()
            self.assertEqual(runner.softnet_environment()["PATH"], runner.SERVICE_PATH)

    def test_supervisor_starts_only_with_the_pinned_tart_identity(self):
        fcntl = Mock(LOCK_EX=2, LOCK_NB=4)
        with TemporaryDirectory() as directory, patch.dict(sys.modules, {"fcntl": fcntl}):
            command_line = ["runner", "--state-dir", directory, "--tart"]
            with (patch.object(sys, "argv", [*command_line, "/tmp/other-tool"]),
                  patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.subprocess, "Popen") as process,
                  patch.object(runner.os, "umask"),
                  patch.object(runner.signal, "signal"),
                  patch.object(runner, "delete_clone") as cleanup,
                  patch.object(runner, "queued_job") as queue,
                  patch.object(runner.time, "sleep", side_effect=KeyboardInterrupt),
                  patch("sys.stderr")):
                with self.assertRaises(SystemExit) as error:
                    runner.main()
                self.assertEqual(error.exception.code, 2)
                command.assert_not_called()
                process.assert_not_called()
                cleanup.assert_not_called()
                queue.assert_not_called()
                fcntl.flock.assert_not_called()
            with (patch.object(sys, "argv", [*command_line, runner.TART]),
                  patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.os, "umask"),
                  patch.object(runner.signal, "signal"),
                  patch.object(runner, "delete_clone") as cleanup,
                  patch.object(runner, "queued_job", return_value=None) as queue,
                  patch.object(runner.time, "sleep", side_effect=KeyboardInterrupt)):
                command.side_effect = subprocess.CalledProcessError(1, "/usr/bin/codesign")
                with self.assertRaises(subprocess.CalledProcessError):
                    runner.main()
                cleanup.assert_not_called()
                queue.assert_not_called()
                fcntl.flock.assert_not_called()
                command.reset_mock()
                command.side_effect = None
                with self.assertRaises(KeyboardInterrupt):
                    runner.main()
                command.assert_called_once_with(
                    ["/usr/bin/codesign", "--verify", "--strict", "-R", runner.TART_SIGNATURE, runner.TART],
                    check=True, timeout=20,
                )
                cleanup.assert_called_once_with(Path(directory) / "active.json")
                fcntl.flock.assert_called_once()

    def test_softnet_blocks_public_host_addresses_and_peers(self):
        output = "en0:\n\tinet 203.0.113.5 netmask 0xffffff00\n\tinet6 fe80::1%en0\n"
        rules = runner.softnet_block_rules(output).split(",")
        self.assertIn("out 203.0.113.5/32", rules)
        self.assertIn("out @host", rules)
        self.assertIn("out @peers", rules)


if __name__ == "__main__":
    unittest.main()
