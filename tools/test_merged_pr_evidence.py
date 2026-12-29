"""Exercise CI reuse against GitHub's pull request, run and artifact metadata."""

from copy import deepcopy
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / ".github/scripts"))
import merged_pr_evidence as reuse


class MergedPullRequestTests(unittest.TestCase):
    def setUp(self):
        self.main = "a" * 40
        self.head = "b" * 40
        self.repo = {"id": reuse.REPOSITORY_ID}
        self.owner = {"id": reuse.OWNER_ID}
        self.pull = {"number": 12, "merge_commit_sha": self.main, "merged_at": "2026-12-28T11:00:00Z",
                     "base": {"ref": "main", "repo": self.repo}, "user": self.owner,
                     "head": {"ref": "ci/reuse", "repo": self.repo, "sha": self.head}}
        self.run = {"id": 18, "head_sha": self.head, "head_branch": "ci/reuse", "repository": self.repo,
                    "head_repository": self.repo, "event": "pull_request", "actor": self.owner,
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
            self.assertEqual(reuse.select(self.main), {"run": 18, "artifact": 25, "pull_request": 12,
                                                       "head": self.head})
        self.assertNotIn("status=success", api.call_args_list[1].args[0])
        self.assertEqual([call.args[0] for call in api.call_args_list[2:]], [
            "actions/runs/18/jobs?per_page=100", "actions/runs/18/artifacts?per_page=100",
        ])

    def test_rejects_invalid_run_ids_before_requesting_run_resources(self):
        for run_id in ("18/extra", "18%2fextra", "18", True, 18.0, 0, -1):
            with self.subTest(run_id=run_id), patch.object(reuse, "api", side_effect=[
                [self.pull], {"workflow_runs": [dict(self.run, id=run_id)]},
            ]) as api:
                self.assertIsNone(reuse.select(self.main))
                self.assertEqual(api.call_count, 2)

    def test_only_allows_known_routes_at_the_http_boundary(self):
        allowed = f"git/commits/{self.head}"
        with patch.dict(os.environ, {"GH_TOKEN": "test"}), patch.object(reuse, "urlopen") as send:
            send.return_value.__enter__.return_value.read.return_value = "{}"
            self.assertEqual(reuse.api(allowed), {})
            self.assertEqual(send.call_args.args[0].full_url, reuse.API + allowed)
            send.reset_mock()
            for route in ("actions/runs/18/extra?per_page=100", "actions/runs/18%2fextra/jobs?per_page=100",
                          f"{allowed}?extra=1", "git/commits/HEAD", "./" + allowed):
                with self.subTest(route=route), self.assertRaisesRegex(ValueError, "Unexpected GitHub evidence"):
                    reuse.api(route)
            send.assert_not_called()

    def test_direct_pushes_and_unlinked_pull_requests_fall_back(self):
        deleted_repo = dict(self.pull["head"], repo=None)
        fork = dict(self.pull["head"], repo={"id": 5})
        wrong_base = dict(self.pull["base"], repo={"id": 5})
        for pulls in ([], [dict(self.pull, merged_at=None)], [dict(self.pull, merge_commit_sha="c" * 40)],
                      [dict(self.pull, head=deleted_repo)], [dict(self.pull, head=fork)],
                      [dict(self.pull, base=wrong_base)]):
            with self.subTest(pulls=pulls), patch.object(reuse, "api", return_value=pulls) as api:
                self.assertIsNone(reuse.select(self.main))
                api.assert_called_once()

    def test_authenticates_the_tree_and_merge_parents_through_github(self):
        source, parent, tree = "c" * 40, "d" * 40, "e" * 40
        merge = {"sha": source, "verification": {"verified": True}, "tree": {"sha": tree},
                 "committer": {"email": "noreply@github.com"},
                 "parents": [{"sha": parent}, {"sha": self.head}]}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            (root / "coverage").mkdir()
            (root / "coverage/ci-evidence.json").write_text(json.dumps({"revision": source}), encoding="utf-8")
            with patch.object(reuse.subprocess, "check_output", return_value=f"{parent}\n{tree}\n"), \
                 patch.object(reuse, "process") as verify, patch.object(reuse, "api", return_value=merge) as api:
                self.assertEqual(reuse.authenticate(self.main, self.head, 12, root), {"source_revision": source})
                api.assert_called_once_with(f"git/commits/{source}")
                verify.assert_called_once_with("verify", self.main, root, pull_request=12, source_revision=source)
                verify.reset_mock()
                for invalid in (dict(merge, verification={"verified": False}),
                                dict(merge, committer={"email": "ci@example.invalid"}),
                                dict(merge, tree={"sha": "f" * 40}),
                                dict(merge, parents=[{"sha": parent}, {"sha": "f" * 40}])):
                    with self.subTest(invalid=invalid), patch.object(reuse, "api", return_value=invalid), \
                         self.assertRaisesRegex(ValueError, "tested PR merge commit does not match main"):
                        reuse.authenticate(self.main, self.head, 12, root)
                verify.assert_not_called()
                earlier = dict(merge, parents=[{"sha": "f" * 40}, {"sha": self.head}])
                with patch.object(reuse, "api", side_effect=[earlier, {"status": "diverged"}]), \
                     self.assertRaisesRegex(ValueError, "tested PR merge commit does not match main"):
                    reuse.authenticate(self.main, self.head, 12, root)
                with patch.object(reuse, "api", side_effect=[earlier, {"status": "ahead"}]) as api:
                    self.assertEqual(reuse.authenticate(self.main, self.head, 12, root), {"source_revision": source})
                    self.assertEqual(api.call_args.args, (f"compare/{'f' * 40}...{parent}",))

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
