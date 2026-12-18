"""Check stock archives in shallow CI and replay every original-input contract."""
from copy import deepcopy
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import verify_original_stock_inspection as verifier


class StockArchiveGroupTests(unittest.TestCase):
    def check_group_mutations(self, package_path, original_groups_sha256):
        package = json.loads((verifier.MERIDIAN_REPO / package_path).read_bytes())
        pin = package["provenance"]["groupSource"]
        self.assertEqual(pin, verifier.GROUP_SOURCES[package["id"]])
        # The digest comes from the two arrays in the pinned historical Git blob.
        groups = [package[level]["groups"] for level in ("detail", "native")]
        encoded = json.dumps(groups, separators=(",", ":")).encode()
        self.assertEqual(hashlib.sha256(encoded).hexdigest(), original_groups_sha256)
        archive = {"id": package["id"], "detail": {"groups": groups[0]}, "native": {"groups": groups[1]}}
        with tempfile.TemporaryDirectory() as folder:
            for level in ("detail", "native"):
                with self.subTest(level=level):
                    original = package[level]["groups"]
                    other = next(group for group in original if group != original[0])
                    package[level]["groups"] = [other, *original[1:]]
                    with patch.object(verifier, "read_group_archive", return_value=archive) as read:
                        with self.assertRaisesRegex(ValueError, f"Changed {level} group membership"):
                            verifier.verify_package(package, package["id"], folder)
                        read.assert_called_once_with(package["id"])
                    package[level]["groups"] = original
            for field in ("meridianRevision", "path", "sha256"):
                with self.subTest(field=field), patch.object(verifier, "read_group_archive") as read:
                    package["provenance"]["groupSource"] = {**pin, field: "changed"}
                    with self.assertRaisesRegex(ValueError, "Unexpected Meridian group source"):
                        verifier.verify_package(package, package["id"], folder)
                    read.assert_not_called()

    def test_vulture_mk_ii_group_membership(self):
        self.check_group_mutations(
            "integration/sh038-vulture-mk-ii/ORIGINAL-INSPECTION.json",
            "79da2b2d38c3f41ce337c8f0f05ae0a55cb301e607d0de74f714f9211697d462",
        )

    def test_vulture_mk_iii_group_membership(self):
        self.check_group_mutations(
            "integration/sh039-vulture-mk-iii/ORIGINAL-INSPECTION.json",
            "2a0c7fee34a90a4b42da8927b1640d5c297e990890ef172aebf0844942f310d9",
        )

    def test_group_archive_hash_checked_before_decode(self):
        pin = verifier.GROUP_SOURCES["SH038"]
        with patch.object(verifier.subprocess, "check_output", return_value=b"wrong archive") as read:
            with self.assertRaisesRegex(ValueError, "Meridian group archive hash mismatch"):
                verifier.read_group_archive("SH038")
            read.assert_called_once()
            self.assertEqual(read.call_args.args[0], [
                "git", "--no-replace-objects", "cat-file", "blob", "--",
                f"{pin['meridianRevision']}:{pin['path']}",
            ])
            self.assertEqual(read.call_args.kwargs["cwd"], verifier.MERIDIAN_REPO)
            self.assertEqual({key: val for key, val in read.call_args.kwargs["env"].items()
                              if key.upper().startswith("GIT_")},
                             {"GIT_ALLOW_PROTOCOL": "", "GIT_NO_LAZY_FETCH": "1"})


def json_bytes(value):
    return json.dumps(value).encode()


def commit_files(directory, files):
    subprocess.run(["git", "init", "-q"], cwd=directory, check=True)
    subprocess.run(["git", "config", "core.autocrlf", "false"], cwd=directory, check=True)
    for name, data in files.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    subprocess.run(["git", "add", "--all"], cwd=directory, check=True)
    subprocess.run(["git", "-c", "user.name=Stock replay fixture", "-c", "user.email=fixture@example.invalid",
                    "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"], cwd=directory, check=True)
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=directory).decode().strip()


class StockArchiveReplayTests(unittest.TestCase):
    """Use real Git reads with minimal, independently constructed source fixtures."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="stock inspection ")
        self.addCleanup(folder.cleanup)
        root = Path(folder.name).resolve()
        self.legacy = root / "legacy repo"
        self.group_repo = root / "group repo"
        self.legacy.mkdir()
        self.group_repo.mkdir()
        self.paths = {identity: root / f"{identity}.json" for identity in verifier.PACKAGE_PATHS}
        legacy_files, group_files = {}, {}
        self.packages = {}
        geometry = "a" * 64
        mesh = {"vertices": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "faces": [[0, 1, 2]],
                "faceMaterials": [0], "license": "MIT", "appearanceLicense": "MIT",
                "materials": [{"name": "paint", "colour": 0x123456ff, "emissive": False}]}
        mesh_toml = ("vertices = [[0,0,0],[1,0,0],[0,1,0]]\nfaces = [[0,1,2]]\nfaceMaterials = [0]\n"
                     'license = "MIT"\nappearanceLicense = "MIT"\n'
                     'materials = [{name="paint",colour=305420031,emissive=false}]\n')
        for identity, path in self.paths.items():
            name = f"Original {identity}"
            sources = {
                "resource": (f'id="{identity}"\nname="{name}"\n[design]\n' + mesh_toml +
                             "[nativeDesign]\n" + mesh_toml).encode(),
                "contract": f'id="{identity}"\nname="{name}"\n[source]\ngeometrySHA256="{geometry}"\n'.encode(),
                "native": json_bytes({"id": identity, "sourceSHA256": geometry, "nativeDesign": mesh}),
                "engineering": json_bytes({"id": identity, "detailedSourceSHA256": geometry,
                                           "metresPerSourceUnitExact": "3/2"}),
                "ownership": json_bytes({"id": identity, "geometrySHA256": geometry}),
                "license": b"Fixture notice\n",
            }
            paths = verifier.LEGACY_PATHS[identity]
            legacy_files.update({paths[key]: raw for key, raw in sources.items()})
            package_mesh = {"vertices": mesh["vertices"], "triangles": mesh["faces"], "groups": [0, 0, 0]}
            group_files[f"{identity}.json"] = json_bytes({"id": identity, "detail": package_mesh,
                                                          "native": package_mesh})
            self.packages[identity] = {"id": identity, "name": name, "schema": 2, "metresPerUnit": 1.5,
                                       "detail": deepcopy(package_mesh), "native": deepcopy(package_mesh),
                                       "faceMaterials": [0], "nativeFaceMaterials": [0],
                                       "materials": [{"name": "paint", "rgb": [18, 52, 86], "alpha": 255,
                                                      "emissive": False}],
                                       "engineering": None, "flight": {"maxSpeed": None}, "clearances": [],
                                       "provenance": {"geometrySHA256": geometry, "license": "Fixture notice\n",
                                                      "sourceFiles": {key: {"path": paths[key], "sha256":
                                                                           hashlib.sha256(raw).hexdigest()}
                                                                      for key, raw in sources.items()}}}
        self.legacy_files = legacy_files
        legacy_revision = commit_files(self.legacy, legacy_files)
        group_revision = commit_files(self.group_repo, group_files)
        group_sources = {}
        for identity, package in self.packages.items():
            name = f"{identity}.json"
            pin = {"meridianRevision": group_revision, "path": name,
                   "sha256": hashlib.sha256(group_files[name]).hexdigest()}
            group_sources[identity] = pin
            package["provenance"].update(legacyRevision=legacy_revision, groupSource=pin)
            self.paths[identity].write_bytes(json_bytes(package))
        for attribute, value in (("LEGACY_REVISION", legacy_revision), ("GROUP_SOURCES", group_sources),
                                 ("PACKAGE_PATHS", self.paths), ("MERIDIAN_REPO", self.group_repo)):
            patcher = patch.object(verifier, attribute, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_both_documented_cli_replays_read_real_git_blobs(self):
        for identity, path in self.paths.items():
            with self.subTest(identity=identity), patch.object(verifier.subprocess, "check_output",
                                                               wraps=subprocess.check_output) as read:
                verifier.main([str(path), str(self.legacy)])
                calls = read.call_args_list
                self.assertEqual(len(calls), 9)
                self.assertEqual(calls[1].args[0], ["git", "--no-replace-objects", "rev-parse", "--is-bare-repository"])
                self.assertEqual(calls[2].args[0], ["git", "--no-replace-objects", "rev-parse", "--show-toplevel"])
                for call in [calls[0], *calls[3:]]:
                    self.assertEqual(call.args[0][:5], ["git", "--no-replace-objects", "cat-file", "blob", "--"])
                    self.assertIn(call.kwargs["cwd"], (self.group_repo, self.legacy))
                    self.assertEqual({key: val for key, val in call.kwargs["env"].items()
                              if key.upper().startswith("GIT_")},
                             {"GIT_ALLOW_PROTOCOL": "", "GIT_NO_LAZY_FETCH": "1"})

    def test_shallow_checkout_replays_only_digest_matched_committed_archive(self):
        historical = verifier.GROUP_SOURCES["SH038"]["meridianRevision"]
        commit_files(self.group_repo, {"separate-commit": b"Retain the original archives.\n"})
        shallow = self.group_repo.parent / "shallow Meridian"
        subprocess.run(["git", "clone", "--quiet", "--depth", "1", "--no-tags",
                        self.group_repo.as_uri(), str(shallow)], check=True)
        with self.assertRaises(subprocess.CalledProcessError):
            verifier.git_bytes(shallow, "cat-file", "-e", f"{historical}^{{commit}}")
        tampered = {"SH038.json": b'{"id":"SH038","detail":{"groups":[9]}}'}
        (shallow / "SH038.json").write_bytes(tampered["SH038.json"])
        with patch.object(verifier, "MERIDIAN_REPO", shallow):
            for path in self.paths.values():
                verifier.main([str(path), str(self.legacy)])
            commit_files(shallow, tampered)
            with self.assertRaisesRegex(ValueError, "Meridian group archive hash mismatch"):
                verifier.main([str(self.paths["SH038"]), str(self.legacy)])

    def test_invalid_package_selection_does_not_read_or_run_git(self):
        canonical = self.paths["SH038"]
        other = canonical.parent / "elsewhere.json"
        other.write_bytes(canonical.read_bytes())
        choices = [other, canonical.parent / ".." / canonical.parent.name / canonical.name]
        with patch.object(verifier, "verify_package") as verify, patch.object(verifier.subprocess, "check_output") as run:
            for path in choices:
                with self.subTest(path=path), self.assertRaises(ValueError):
                    verifier.main([str(path), str(self.legacy)])
            verify.assert_not_called()
            run.assert_not_called()
        canonical.unlink()
        try:
            canonical.symlink_to(other)
        except OSError:
            self.skipTest("Symlink creation unavailable")
        with self.assertRaisesRegex(ValueError, "redirects"):
            verifier.verify(canonical, self.legacy)

    def test_script_entry_point_refuses_unselected_package(self):
        with patch.object(sys, "argv", [verifier.__file__, str(self.paths["SH038"]), str(self.legacy)]):
            with self.assertRaisesRegex(ValueError, "Choose a bundled stock inspection package"):
                runpy.run_path(verifier.__file__, run_name="__main__")

    def test_repository_selection_is_a_directory_at_git_root(self):
        bare = self.legacy.parent / "bare repo.git"
        subprocess.run(["git", "clone", "--bare", "-q", str(self.legacy), str(bare)], check=True)
        for selected in (self.legacy, bare):
            self.assertEqual(verifier.checked_repository(selected), selected)
        for selected in (self.legacy / "Sources", self.legacy / ".git", self.legacy / ".git" / "objects",
                         bare / "objects", self.legacy.parent):
            with self.subTest(path=selected), self.assertRaisesRegex(ValueError, "root of the legacy repository"):
                verifier.checked_repository(selected)
        with self.assertRaisesRegex(ValueError, "must be a directory"):
            verifier.checked_repository(self.paths["SH038"])
        verifier.main([str(self.paths["SH038"]), str(bare)])

    @unittest.skipUnless(os.name == "posix", "Windows does not permit CR or LF in directory names")
    def test_posix_repository_root_preserves_trailing_carriage_return_and_line_feed(self):
        for bare in (False, True):
            for suffix in ("\r", "\n"):
                with self.subTest(bare=bare, suffix=repr(suffix)):
                    name = ("bare" if bare else "worktree") + suffix
                    target = self.legacy.parent / name
                    mode = ["--bare"] if bare else []
                    subprocess.run(["git", "clone", "-q", *mode, str(self.legacy), str(target)], check=True)
                    self.assertEqual(verifier.checked_repository(target), target)
                    verifier.main([str(self.paths["SH038"]), str(target)])

    def test_inherited_repository_selectors_do_not_redirect_either_archive(self):
        foreign = self.group_repo / ".git"
        overrides = {"GIT_DIR": str(foreign), "GIT_WORK_TREE": str(self.group_repo),
                     "GIT_COMMON_DIR": str(foreign), "GIT_OBJECT_DIRECTORY": str(foreign / "objects"),
                     "GIT_ALTERNATE_OBJECT_DIRECTORIES": str(foreign / "objects"),
                     "GIT_NAMESPACE": "unrelated", "GIT_CONFIG_COUNT": "1",
                     "GIT_CONFIG_KEY_0": "core.worktree", "GIT_CONFIG_VALUE_0": str(self.group_repo)}
        with patch.dict(os.environ, overrides):
            for path in self.paths.values():
                verifier.main([str(path), str(self.legacy)])
            with self.assertRaisesRegex(ValueError, "root of the legacy repository"):
                verifier.checked_repository(self.legacy / ".git")

    def test_replacement_refs_do_not_change_immutable_legacy_or_meridian_reads(self):
        identity = "SH038"
        group_pin = verifier.GROUP_SOURCES[identity]
        for repository, spec in ((self.legacy, f"{verifier.LEGACY_REVISION}:LICENSE"),
                                 (self.group_repo, f"{group_pin['meridianRevision']}:{group_pin['path']}")):
            original = subprocess.check_output(["git", "rev-parse", spec], cwd=repository).decode().strip()
            changed_bytes = b"different fixture object\n"
            changed = subprocess.check_output(["git", "hash-object", "-w", "--stdin"], cwd=repository,
                                              input=changed_bytes).decode().strip()
            subprocess.run(["git", "replace", original, changed], cwd=repository, check=True)
            self.assertEqual(subprocess.check_output(["git", "cat-file", "blob", spec], cwd=repository), changed_bytes)
            self.assertNotEqual(verifier.git_bytes(repository, "cat-file", "blob", "--", spec), changed_bytes)
        verifier.main([str(self.paths[identity]), str(self.legacy)])

    def test_group_archive_identity_and_group_types_are_independent_checks(self):
        package = deepcopy(self.packages["SH038"])
        package["native"]["groups"][0] = False
        with self.assertRaisesRegex(ValueError, "Changed native group membership"):
            verifier.verify_package(package, "SH038", self.legacy)
        package = self.packages["SH038"]
        with patch.object(verifier, "read_group_archive", return_value={"id": "SH039"}):
            with self.assertRaisesRegex(ValueError, "Meridian group archive identity mismatch"):
                verifier.verify_package(package, "SH038", self.legacy)

    def test_independent_original_contract_mutations_refuse(self):
        original = self.packages["SH038"]
        mutations = (
            (("id",), "SH039", "Invalid stock identity"),
            (("provenance", "legacyRevision"), "wrong", "Unexpected legacy revision"),
            (("provenance", "sourceFiles", "license", "sha256"), "wrong", "Source mismatch"),
            (("provenance", "sourceFiles", "license", "path"), "wrong", "Source mismatch"),
            (("name",), "wrong", "Source identity mismatch"),
            (("provenance", "geometrySHA256"), "wrong", "Geometry binding mismatch"),
            (("provenance", "license"), "wrong", "Source notice mismatch"),
            (("engineering",), {}, "Expected an inspection archive"),
            (("flight", "maxSpeed"), 1, "Expected an inspection archive"),
            (("clearances",), [{}], "Expected an inspection archive"),
            (("schema",), 1, "Expected an inspection archive"),
            (("metresPerUnit",), 1, "Original scale mismatch"),
            (("detail", "vertices"), [], "Changed detail geometry"),
            (("native", "triangles"), [], "Changed native geometry"),
            (("faceMaterials",), [1], "Changed detail materials"),
            (("nativeFaceMaterials",), [1], "Changed native materials"),
            (("materials",), [], "Changed detail palette"),
        )
        for keys, value, message in mutations:
            with self.subTest(keys=keys):
                package = deepcopy(original)
                target = package
                for key in keys[:-1]:
                    target = target[key]
                target[keys[-1]] = value
                with self.assertRaisesRegex(ValueError, message):
                    verifier.verify_package(package, "SH038", self.legacy)

    def test_hash_consistent_but_incoherent_legacy_mesh_or_appearance_refuses(self):
        identity = "SH038"
        paths = verifier.LEGACY_PATHS[identity]
        native = json.loads(self.legacy_files[paths["native"]])
        native["nativeDesign"]["vertices"][0][0] = 2
        mutations = (
            ("native", json_bytes(native), "Archived native mesh mismatch"),
            ("resource", self.legacy_files[paths["resource"]].replace(b'appearanceLicense = "MIT"',
                                                                     b'appearanceLicense = "other"', 1),
             "Unexpected detail appearance"),
        )
        for key, raw, message in mutations:
            with self.subTest(key=key):
                changed = {**self.legacy_files, paths[key]: raw}
                revision = commit_files(self.legacy, changed)
                package = deepcopy(self.packages[identity])
                package["provenance"]["legacyRevision"] = revision
                package["provenance"]["sourceFiles"][key]["sha256"] = hashlib.sha256(raw).hexdigest()
                with patch.object(verifier, "LEGACY_REVISION", revision):
                    with self.assertRaisesRegex(ValueError, message):
                        verifier.verify_package(package, identity, self.legacy)
