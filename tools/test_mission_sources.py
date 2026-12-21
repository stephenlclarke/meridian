"""Exercise retained mission source and notice bindings against the current lock."""

import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
import tomllib
import unittest
from unittest.mock import patch


REPOSITORY = Path(__file__).resolve().parents[1]
CRATE = Path("crates/meridian-missions")
SPEC = importlib.util.spec_from_file_location(
    "mission_source_verifier", REPOSITORY / CRATE / "tools/verify_sources.py")
VERIFIER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERIFIER)


class SharedMissionNoticeTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        catalogue = CRATE / "notices/shared-lock/RESOLVED-DEPENDENCIES.json"
        classification = CRATE / "notices/shared-lock/VENDOR-CLASSIFICATION.json"
        self.catalogue = json.loads((REPOSITORY / catalogue).read_bytes())
        vendor = json.loads((REPOSITORY / classification).read_bytes())
        self.classification_path = self.root / classification
        files = {Path("Cargo.lock"), catalogue, classification, CRATE / "vendor/meridian.patch"}
        files.update(Path(member["manifestPath"]) for member in self.catalogue["workspaceMembers"])
        for dependency in self.catalogue["dependencies"]:
            for section in ("notices", "sourceEvidence", "canonicalTerms"):
                files.update(Path(item["file"]) for item in dependency.get(section, ()))
        for package in vendor["packages"]:
            files.update(Path(item["path"]) for item in package["files"])
        for relative in files:
            destination = self.root / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REPOSITORY / relative, destination)
        self.catalogue_path = self.root / catalogue
        patcher = patch.object(VERIFIER, "ROOT", self.root / CRATE)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_exact_current_lock_and_retained_evidence_pass(self):
        locked = tomllib.loads((self.root / "Cargo.lock").read_text())["package"]
        workspace_names = {
            tomllib.loads(path.read_text())["package"]["name"]
            for path in (REPOSITORY / "crates").glob("*/Cargo.toml")
        }
        result = VERIFIER.verify_shared_lock()
        self.assertEqual(result["lockIdentities"], len(locked))
        self.assertEqual(result["thirdPartyPackages"],
                         sum(row["name"] not in workspace_names for row in locked))
        self.assertGreater(result["retainedReferences"], result["thirdPartyPackages"])

    def test_historical_cc_notice_cannot_clear_current_shared_lock(self):
        dependency = next(row for row in self.catalogue["dependencies"] if row["name"] == "cc")
        self.assertNotEqual(dependency["version"], "1.11.2")
        dependency["version"] = "1.11.2"
        self.catalogue_path.write_text(json.dumps(self.catalogue), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "identities differ"):
            VERIFIER.verify_shared_lock()

    def test_lock_byte_change_refuses_before_relabelling_the_catalogue(self):
        with (self.root / "Cargo.lock").open("ab") as stream:
            stream.write(b"\n# fixture mutation\n")
        with self.assertRaisesRegex(ValueError, "catalogue is stale"):
            VERIFIER.verify_shared_lock()

    def test_changed_retained_notice_refuses(self):
        item = next(row["notices"][0] for row in self.catalogue["dependencies"] if row.get("notices"))
        path = self.root / item["file"]
        path.write_bytes(path.read_bytes() + b"\nfixture mutation\n")
        with self.assertRaisesRegex(ValueError, "retained evidence changed"):
            VERIFIER.verify_shared_lock()

    def test_stale_vendor_patch_hash_refuses(self):
        data = json.loads(self.classification_path.read_bytes())
        data["patchSHA256"] = "0" * 64
        self.classification_path.write_text(json.dumps(data), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "vendor patch differs"):
            VERIFIER.verify_shared_lock()

    def test_stale_effective_vendor_manifest_refuses(self):
        dependency = next(row for row in self.catalogue["dependencies"] if row["name"] == "mlua")
        dependency["effectiveManifestSHA256"] = "0" * 64
        self.catalogue_path.write_text(json.dumps(self.catalogue), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "effective vendor manifest differs"):
            VERIFIER.verify_shared_lock()

    def test_vendor_classification_requires_each_locked_path_package_once(self):
        data = json.loads(self.classification_path.read_bytes())
        packages = data["packages"]
        removed = next(package for package in packages if package["name"] == "mlua")
        incomplete = [package for package in packages if package is not removed]
        for changed in (incomplete, packages + [removed]):
            with self.subTest(count=len(changed)):
                data["packages"] = changed
                self.classification_path.write_text(json.dumps(data), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "vendor classification identities differ"):
                    VERIFIER.verify_shared_lock()

    def test_changed_maintained_allocator_source_refuses(self):
        path = self.root / CRATE / "vendor/mlua/src/memory.rs"
        path.write_bytes(path.read_bytes() + b"\n// fixture mutation\n")
        with self.assertRaisesRegex(ValueError, "vendor source changed"):
            VERIFIER.verify_shared_lock()


class FrozenMissionSourceTests(unittest.TestCase):
    def test_published_compatibility_corpus_retains_all_named_invocations(self):
        result = VERIFIER.verify(None)
        self.assertEqual(result["frozenInvocationsAuthored"], 139)
        self.assertGreater(result["corpusPayloads"], 0)
        self.assertGreater(result["noticePackages"], 0)
        self.assertEqual(result["originalSourcesChecked"], 0)


if __name__ == "__main__":
    unittest.main()
