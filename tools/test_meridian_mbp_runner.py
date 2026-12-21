"""Check the MacBook supervisor's admission boundary without registering a runner."""

from copy import deepcopy
import importlib.util
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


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
        replies = [{"workflow_runs": [self.run]}, {"jobs": [self.job]}]
        with patch.object(runner, "github", side_effect=replies):
            self.assertEqual(runner.queued_job(), runner.Job(10, 2, 30, "a" * 40, "pull_request"))
        old_attempt = deepcopy(self.job)
        old_attempt["labels"][-1] = "meridian-10-1"
        with patch.object(runner, "github", side_effect=[replies[0], {"jobs": [old_attempt]}]):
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


if __name__ == "__main__":
    unittest.main()
