"""Replay the original mission importer against the committed frozen payloads."""

from hashlib import sha1, sha256
import json
from pathlib import Path
import runpy
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch


CRATE = Path(__file__).resolve().parents[1] / "crates/meridian-mission-content"
IMPORTER = runpy.run_path(CRATE / "tools/import_frozen.py")["import_source"]
# The original importer emits this registry before rustfmt formats it.
RAW_REGISTRY_SHA256 = "d940ab2156985e61ac95f4c2d65ba5361c8a9078341693d145f57aae11c02a1b"


class FrozenImportTests(unittest.TestCase):
    def test_replays_published_pack_payloads_and_registry(self):
        expected = json.loads((CRATE / "SOURCE.json").read_bytes())
        blobs = {}
        for row in expected["files"]:
            contents = (CRATE / row["destination"]).read_bytes()
            self.assertEqual(sha256(contents).hexdigest(), row["sha256"])
            blobs[row["path"]] = contents
        blobs["LICENSE"] = (CRATE / "notices/ORIGINAL-L337-MIT.txt").read_bytes()
        # Archived Swift files are outside this checkout. Their public digest
        # declarations are the Git service input for this replay test.
        references = {
            row["digest_source"]: (
                row["definition"] + '\nstatic let digest = "' + row["expected_legacy_digest"] + '"\n'
            ).encode()
            for row in expected["packs"] if row["digest_basis"] == "OriginalGeometryRequired"
        }

        def git(command, *, cwd):
            self.assertEqual(cwd, workspace / "reference")
            self.assertEqual(command[0], "git")
            args = command[1:]
            if args == ["rev-parse", "HEAD"]:
                return expected["sourceRevision"].encode() + b"\n"
            if args == ["rev-parse", expected["sourceRevision"] + "^{tree}"]:
                return expected["sourceTree"].encode() + b"\n"
            if args[0] == "ls-tree":
                return ("\n".join(sorted(row["path"] for row in expected["files"])) + "\n").encode()
            action, expression = args
            revision, name = expression.split(":", 1)
            self.assertEqual(revision, expected["sourceRevision"])
            payload = blobs.get(name, references.get(name))
            if payload is None:
                self.assertIn(name, {row["path"] for row in expected["referenceDefinitions"]})
                payload = b"Reference-only fixture"
            if action == "show":
                return payload
            self.assertEqual(action, "rev-parse")
            return sha1(f"blob {len(payload)}\0".encode() + payload).hexdigest().encode() + b"\n"

        with TemporaryDirectory() as directory:
            workspace = Path(directory)
            (workspace / "src").mkdir()
            (workspace / "notices").mkdir()
            with patch("subprocess.check_output", side_effect=git):
                self.assertEqual(IMPORTER(workspace / "reference", workspace), (42, 1, 95))
            manifest = (workspace / "SOURCE.json").read_bytes()
            self.assertNotIn(b"\r\n", manifest)
            actual = json.loads(manifest)
            self.assertEqual(actual["files"], expected["files"])
            self.assertEqual(actual["packs"], expected["packs"])
            self.assertEqual(actual["sourceLicense"], expected["sourceLicense"])
            self.assertEqual([row["path"] for row in actual["referenceDefinitions"]],
                             [row["path"] for row in expected["referenceDefinitions"]])
            self.assertEqual(sha256((workspace / "src/generated.rs").read_bytes()).hexdigest(), RAW_REGISTRY_SHA256)
            for row in expected["files"]:
                self.assertEqual((workspace / row["destination"]).read_bytes(), blobs[row["path"]])

    def test_refuses_unpinned_tree_before_emitting_files(self):
        with TemporaryDirectory() as directory:
            workspace = Path(directory)
            with patch("subprocess.check_output", side_effect=[
                IMPORTER.__globals__["REVISION"].encode(), b"unapproved tree",
            ]), self.assertRaises(AssertionError):
                IMPORTER(workspace / "reference", workspace)
            self.assertEqual(list(workspace.iterdir()), [])
