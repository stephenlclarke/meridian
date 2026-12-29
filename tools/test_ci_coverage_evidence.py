"""Verify exact coverage transfer between the isolated VM and GitHub."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from coverage import CoverageData

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / ".github/scripts"))
import ci_coverage_evidence as evidence
from combine_ci_python_coverage import combine


class CoverageEvidenceTests(unittest.TestCase):
    revision = "a" * 40
    tree = "c" * 40

    def setUp(self):
        directory = self.enterContext(tempfile.TemporaryDirectory())
        self.source = Path(directory).resolve() / "guest & coverage"
        self.target = self.source.with_name("host & scanner")
        coverage = self.source / "coverage"
        coverage.mkdir(parents=True)
        for name in evidence.REPORTS:
            (coverage / name).write_text("measured data\n", encoding="utf-8")
        self.enterContext(patch.object(evidence.subprocess, "check_output", return_value=f"{self.revision}\n{self.tree}\n"))

    def test_accepts_the_exact_artifact_and_rebinds_source_paths(self):
        path = self.source / "coverage/lcov.info"
        path.write_text(f"SF:{self.source}/crates/lib.rs\nDA:8,3\nend_of_record\n", encoding="utf-8")
        report = self.source / "coverage/python.xml"
        report.write_text(
            f"<sources><source>{evidence.escape(str(self.source))}</source></sources>",
            encoding="utf-8",
        )
        evidence.process("record", self.revision, self.source)
        shutil.copytree(self.source, self.target)
        evidence.process("verify", self.revision, self.target)
        evidence.process("rebind", self.revision, self.target)
        self.assertEqual(
            (self.target / "coverage/lcov.info").read_text(encoding="utf-8"),
            f"SF:{self.target}/crates/lib.rs\nDA:8,3\nend_of_record\n",
        )
        self.assertEqual(
            (self.target / "coverage/python.xml").read_text(encoding="utf-8"),
            f"<sources><source>{evidence.escape(str(self.target))}</source></sources>",
        )
        self.assertIn(str(self.source), path.read_text(encoding="utf-8"))

    def test_rejects_the_wrong_commit_and_missing_or_tampered_reports(self):
        evidence.process("record", self.revision, self.source)
        with self.assertRaisesRegex(ValueError, "checked out revision"):
            evidence.process("verify", "b" * 40, self.source)
        report = self.source / "coverage/studio-smoke.xml"
        report.write_text("different data\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "recorded revision and hashes"):
            evidence.process("verify", self.revision, self.source)
        report.unlink()
        with self.assertRaisesRegex(ValueError, "Missing measured coverage"):
            evidence.process("record", self.revision, self.source)

    def test_cli_rejects_a_receipt_without_an_absolute_origin(self):
        with patch.object(evidence, "ROOT", self.source), patch.object(
            sys, "argv", ["ci_coverage_evidence.py", "record", self.revision],
        ):
            evidence.main()
        receipt = self.source / "coverage/ci-evidence.json"
        data = json.loads(receipt.read_text(encoding="utf-8"))
        data["checkout"] = "relative/worker"
        receipt.write_text(json.dumps(data), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "no valid originating checkout"):
            evidence.process("verify", self.revision, self.source)

    def test_combines_suite_and_studio_without_admitting_empty_receipts(self):
        report_paths = [self.source / name for name in ("suite.data", "studio.data")]
        output = self.source / "combined.data"
        expected = {"tools/work.py": {2, 4}, "tools/hull_studio/studio.py": {3, 7}}
        for report, (source, lines) in zip(report_paths, expected.items(), strict=True):
            database = CoverageData(str(report))
            database.add_lines({source: lines})
            database.write()
        combine(output, report_paths)
        result = CoverageData(str(output))
        result.read()
        self.assertEqual({name: set(result.lines(name)) for name in result.measured_files()}, expected)
        for report in report_paths:
            with self.subTest(report=report):
                payload = report.read_bytes()
                report.unlink()
                with self.assertRaisesRegex(ValueError, "No measured Python lines"):
                    combine(output, report_paths)


class MergedCoverageEvidenceTests(unittest.TestCase):
    def test_rebinds_identical_git_tree_and_rejects_unproven_coverage(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, text=True).strip()

            git("init", "-q")
            git("config", "user.name", "CI fixture")
            git("config", "user.email", "ci@example.invalid")
            git("config", "commit.gpgsign", "false")
            source = root / "tracked.rs"
            source.write_text("fn one() {}\n", encoding="utf-8")
            git("add", "tracked.rs")
            git("commit", "-qm", "PR test checkout")
            tested = git("rev-parse", "HEAD")
            (root / "coverage").mkdir()
            for name in evidence.REPORTS:
                (root / "coverage" / name).write_text("measured data\n", encoding="utf-8")
            evidence.process("record", tested, root, pull_request=12)

            git("commit", "-qm", "Squash commit with identical files", "--allow-empty")
            merged = git("rev-parse", "HEAD")
            self.assertNotEqual(tested, merged)
            evidence.process("verify", merged, root, pull_request=12, source_revision=tested)
            evidence.process("rebind", merged, root, pull_request=12, source_revision=tested)
            with self.assertRaisesRegex(ValueError, "recorded revision"):
                evidence.process("verify", merged, root)
            with self.assertRaisesRegex(ValueError, "merged PR and its exact Git tree"):
                evidence.process("verify", merged, root, pull_request=13, source_revision=tested)
            with self.assertRaisesRegex(ValueError, "merged PR and its exact Git tree"):
                evidence.process("verify", merged, root, pull_request=12, source_revision=merged)

            source.write_text("fn two() {}\n", encoding="utf-8")
            git("commit", "-qam", "Different files on main")
            with self.assertRaisesRegex(ValueError, "merged PR and its exact Git tree"):
                evidence.process("rebind", git("rev-parse", "HEAD"), root, pull_request=12, source_revision=tested)
                report.write_bytes(payload)
