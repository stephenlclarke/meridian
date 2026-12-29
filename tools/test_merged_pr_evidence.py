"""Exercise CI reuse against GitHub's pull request, run and artifact metadata."""

from copy import deepcopy
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / ".github/scripts"))
import merged_pr_evidence as reuse


class MergedPullRequestTests(unittest.TestCase):
    def setUp(self):
        self.main = "a" * 40
        self.head = "b" * 40
        self.repo = {"id": reuse.REPOSITORY_ID}
        self.pull = {"number": 12, "merge_commit_sha": self.main, "merged_at": "2026-12-28T11:00:00Z",
                     "base": {"ref": "main", "repo": self.repo},
                     "head": {"ref": "ci/reuse", "repo": self.repo, "sha": self.head}}
        self.run = {"id": 18, "head_sha": self.head, "head_branch": "ci/reuse", "repository": self.repo,
                    "head_repository": self.repo, "event": "pull_request",
                    "path": ".github/workflows/ci.yml", "status": "completed", "conclusion": "success",
                    "created_at": "2026-12-28T10:00:00Z"}
        self.jobs = [dict(name=name, head_sha=self.head, conclusion="success", run_attempt=6,
                          started_at="2026-12-28T10:20:00Z", completed_at="2026-12-28T10:40:00Z",
                          steps=[{"name": "Measure all macOS coverage and record the source", "conclusion": "success"}])
                     for name in sorted(reuse.CHECKS)]
        self.artifact = {"id": 25, "name": "coverage-reports-1", "expired": False,
                         "workflow_run": {"id": self.run["id"], "head_sha": self.head},
                         "created_at": "2026-12-28T10:39:30Z"}

    def test_selects_the_artifact_from_the_carried_forward_successful_job(self):
        stale = dict(self.artifact, id=24, created_at="2026-12-28T10:19:30Z")
        with patch.object(reuse, "api", side_effect=[
            [self.pull], {"workflow_runs": [self.run]}, {"jobs": self.jobs}, {"artifacts": [stale, self.artifact]},
        ]) as api:
            self.assertEqual(reuse.select(self.main), {"run": 18, "artifact": 25, "pull_request": 12})
        self.assertNotIn("status=success", api.call_args_list[1].args[0])

    def test_fork_must_match_the_head_repository_of_the_base_workflow_run(self):
        fork = {"id": 5}
        pull = dict(self.pull, head=dict(self.pull["head"], repo=fork))
        run = dict(self.run, head_repository=fork)
        with patch.object(reuse, "api", side_effect=[
            [pull], {"workflow_runs": [self.run, run]}, {"jobs": self.jobs}, {"artifacts": [self.artifact]},
        ]):
            self.assertEqual(reuse.select(self.main), {"run": 18, "artifact": 25, "pull_request": 12})
        with patch.object(reuse, "api", side_effect=[[pull], {"workflow_runs": [self.run]}]):
            self.assertIsNone(reuse.select(self.main))

    def test_direct_pushes_and_unlinked_pull_requests_fall_back(self):
        deleted_repo = dict(self.pull["head"], repo=None)
        wrong_base = dict(self.pull["base"], repo={"id": 5})
        for pulls in ([], [dict(self.pull, merged_at=None)], [dict(self.pull, merge_commit_sha="c" * 40)],
                      [dict(self.pull, head=deleted_repo)], [dict(self.pull, base=wrong_base)]):
            with self.subTest(pulls=pulls), patch.object(reuse, "api", return_value=pulls) as api:
                self.assertIsNone(reuse.select(self.main))
                api.assert_called_once()

    def test_a_newer_failed_qualification_cannot_reuse_an_old_pass(self):
        for conclusion in (None, "cancelled", "failure"):
            newer = dict(self.run, id=19, created_at="2026-12-28T10:15:00Z", conclusion=conclusion)
            with self.subTest(conclusion=conclusion), patch.object(
                reuse, "api", side_effect=[[self.pull], {"workflow_runs": [self.run, newer]}],
            ):
                self.assertIsNone(reuse.select(self.main))

    def test_missing_failed_or_unmeasured_checks_fall_back(self):
        failed = [dict(self.jobs[0], conclusion="failure"), *self.jobs[1:]]
        late = [dict(self.jobs[0], completed_at="2026-12-28T11:10:00Z"), *self.jobs[1:]]
        docs_only = deepcopy(self.jobs)
        for job in docs_only:
            job["steps"][0]["conclusion"] = "skipped"
        for jobs in (self.jobs[1:], failed, late, docs_only):
            with self.subTest(jobs=jobs), patch.object(reuse, "api", side_effect=[
                [self.pull], {"workflow_runs": [self.run]}, {"jobs": jobs},
            ]):
                self.assertIsNone(reuse.select(self.main))

    def test_expired_or_ambiguous_artifacts_fall_back(self):
        wrong_run = dict(self.artifact, workflow_run={"id": 19, "head_sha": self.head})
        for artifacts in ([], [dict(self.artifact, expired=True)], [wrong_run],
                          [self.artifact, dict(self.artifact, id=27)]):
            with self.subTest(artifacts=artifacts), patch.object(reuse, "api", side_effect=[
                [self.pull], {"workflow_runs": [self.run]}, {"jobs": self.jobs}, {"artifacts": artifacts},
            ]):
                self.assertIsNone(reuse.select(self.main))
