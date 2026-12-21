"""Check the MacBook supervisor's admission boundary without registering a runner."""

from copy import deepcopy
import importlib.util
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch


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
            "name": runner.JOB_NAME,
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
            self.assertEqual(runner.queued_job(), runner.Job(10, 2, 30, "a" * 40, "pull_request"))
            self.assertIn("status=in_progress", api.call_args_list[1].args[0])
            self.assertTrue(api.call_args_list[1].kwargs["paginate"])
        old_attempt = deepcopy(self.job)
        old_attempt["labels"][-1] = "meridian-10-1"
        with patch.object(runner, "github", side_effect=[*pages, {"jobs": [old_attempt]}]):
            self.assertIsNone(runner.queued_job())

    def test_registration_rejects_weaker_approval_or_a_changed_job(self):
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request")
        with patch.object(runner, "github", return_value={"approval_policy": "first_time_contributors"}) as api:
            with self.assertRaisesRegex(RuntimeError, "all outside contributors"):
                runner.verify_before_registration(selected)
            api.assert_called_once_with("actions/permissions/fork-pr-contributor-approval")
        approval = {"approval_policy": "all_external_contributors"}
        for job in (self.job | {"status": "in_progress"}, self.job | {"head_sha": "b" * 40}):
            with self.subTest(job=job), patch.object(runner, "github", side_effect=[approval, self.run, job]):
                with self.assertRaisesRegex(RuntimeError, "job changed"):
                    runner.verify_before_registration(selected)
        with patch.object(runner, "github", side_effect=[approval, self.run, self.job]):
            runner.verify_before_registration(selected)

    def test_retries_assignment_and_rejects_another_runner(self):
        worker = Mock()
        worker.poll.return_value = None
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request")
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
                runner.wait_for_guest("tart", "meridian-job", vm)
            runner.wait_for_guest("tart", "meridian-job", vm)

    def test_allows_only_a_short_exit_grace_after_cancellation(self):
        worker = Mock()
        worker.wait.side_effect = subprocess.TimeoutExpired("tart", 15)
        selected = runner.Job(10, 2, 30, "a" * 40, "pull_request")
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
            with (patch.object(runner.subprocess, "run") as command,
                  patch.object(runner.subprocess, "check_output", return_value=b"[]"),
                  patch.object(runner, "github", side_effect=[{"runners": registry}, {"runners": registry[1:]}])):
                runner.delete_clone("tart", state)
                deleted = [call.args[0][-1] for call in command.call_args_list if "DELETE" in call.args[0]]
                self.assertEqual(deleted, [f"repos/{runner.REPO}/actions/runners/22"])
            self.assertFalse(state.exists())

    def test_softnet_blocks_public_host_addresses_and_peers(self):
        output = "en0:\n\tinet 203.0.113.5 netmask 0xffffff00\n\tinet6 fe80::1%en0\n"
        rules = runner.softnet_block_rules(output).split(",")
        self.assertIn("out 203.0.113.5/32", rules)
        self.assertIn("out @host", rules)
        self.assertIn("out @peers", rules)


if __name__ == "__main__":
    unittest.main()
