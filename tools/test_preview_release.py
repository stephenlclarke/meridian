"""Offline regressions for version selection, retention and downloaded bytes."""
import tempfile
import argparse
import contextlib
import hashlib
import io
import json
import platform
import plistlib
import stat
import struct
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import call, patch
from zipfile import ZipFile, ZipInfo

import preview_release as release
from macos_dev_notices import stage_notices


def workflow_run(identifier, branch, **changes):
    created = f"2026-12-27T00:{identifier:02}:00Z"
    row = dict(id=identifier, head_sha="a" * 40, head_branch=branch, event="push",
               status="completed", conclusion="success", run_attempt=1,
               created_at=created, run_started_at=created)
    return dict(row, **changes)


def successful_jobs(checks):
    return [dict(name=name, conclusion="success") for name in checks]


WINDOWS_LAUNCHER = (
    b'@echo off\r\nsetlocal\r\npushd "%~dp0" || exit /b 1\r\n'
    b'"%~dp0bin\\meridian-desktop.exe" --save-dir "%~dp0saves-stable-test"\r\n'
    b'set "MERIDIAN_EXIT=%ERRORLEVEL%"\r\npopd\r\nexit /b %MERIDIAN_EXIT%\r\n'
)


NOTICE = b"Stable source notice fixture\n"
NOTICE_PINS = {"LICENSE": {"sourcePath": "LICENSE", "bytes": len(NOTICE),
                           "sha256": hashlib.sha256(NOTICE).hexdigest()}}
NOTICE_SOURCE = "a" * 40, "c" * 40, NOTICE_PINS
MAC_EXECUTABLE_HEADER = struct.pack("<8I", 0xFEEDFACF, 0x0100000C, 0, 2, 0, 0, 0, 0)


def windows_package(path, *, omit=None, executable_machine=0x8664, extra=None,
                    wrapper="Meridian", launcher=WINDOWS_LAUNCHER, pe_invalid=None,
                    notice_mode=None):
    overlapping = pe_invalid == "virtual-overlap"
    image = bytearray(1536 if overlapping else 1024)
    image[:2] = b"MZ"
    struct.pack_into("<I", image, 0x3C, 128)
    image[128:132] = b"PE\0\0"
    characteristics = 0x0002 if pe_invalid != "characteristics" else 0x2000
    struct.pack_into("<HH", image, 132, executable_machine, 2 if overlapping else 1)
    struct.pack_into("<HHH", image, 148, 240, characteristics, 0x20B)
    entry = {"entry-in-file-padding": 4096 + 128, "entry-in-zero-fill": 4096 + 512}.get(pe_invalid, 4096)
    struct.pack_into("<I", image, 152 + 16, entry)
    section_alignment = 0 if pe_invalid == "zero-alignment" else 4096
    file_alignment = 768 if pe_invalid == "bad-file-alignment" else 512
    struct.pack_into("<II", image, 152 + 32, section_alignment, file_alignment)
    struct.pack_into("<II", image, 152 + 56, 8192, 512)
    struct.pack_into("<I", image, 152 + 108, 16)
    image[392:400] = b".text\0\0\0"
    address = 4097 if pe_invalid == "section-alignment" else 4096
    raw_offset = {"out-of-bounds": 1024, "raw-alignment": 513}.get(pe_invalid, 512)
    virtual_size = 640 if pe_invalid == "entry-in-zero-fill" else 128
    struct.pack_into("<IIII", image, 400, virtual_size, address, 512, raw_offset)
    struct.pack_into("<I", image, 392 + 36, 0x40000040 if pe_invalid == "no-execute" else 0x60000020)
    image[512] = 0xC3
    if overlapping:
        image[432:440] = b".rdata\0\0"
        struct.pack_into("<IIII", image, 440, 128, 4096, 512, 1024)
        struct.pack_into("<I", image, 432 + 36, 0x40000040)
    if pe_invalid == "truncated":
        image = image[:154]
    inventory = {"status": "EXACT_SOURCE_INVENTORY", "sourceTrees": {"a" * 40: "c" * 40},
                 "files": NOTICE_PINS, "noticeCount": 1, "fleetHulls": [], "fleetHullCount": 0}
    members = {
        "Launch Meridian.cmd": launcher,
        "bin/meridian-desktop.exe": image,
        "README.txt": b"Unpack the complete archive.",
        "SOURCE-NOTICE-INVENTORY.json": b"{}" if notice_mode == "malformed" else json.dumps(inventory),
        "notices/LICENSE": b"Altered notice content." if notice_mode == "wrong-bytes" else NOTICE,
    }
    with ZipFile(path, "w") as bundle:
        for name, data in members.items():
            if name != omit:
                bundle.writestr(f"{wrapper}/{name}", data)
        if extra is not None:
            bundle.writestr(extra, b"unexpected")


def macos_package(path, *, extra=None, notice_mode=None, decoy=False):
    resources = "NoticesOnly/Contents/Resources" if decoy else "Meridian.app/Contents/Resources"
    files = [{"source": name, "path": f"{resources}/Notices/{name}", "bytes": len(NOTICE),
              "sha256": NOTICE_PINS["LICENSE"]["sha256"]} for name in ("LICENSE", "Cargo.lock")]
    inventory = {"source": "a" * 40, "tree": "c" * 40, "files": files}
    with ZipFile(path, "w") as bundle:
        bundle.writestr("Wrapper/Meridian.app/Contents/Info.plist", plistlib.dumps({"CFBundleExecutable": "LaunchMeridian"}))
        bundle.writestr(f"Wrapper/{resources}/SOURCE-NOTICE-INVENTORY.json", json.dumps(inventory))
        for row in files:
            if row["source"] != "Cargo.lock" or notice_mode != "missing":
                bundle.writestr(f"Wrapper/{row['path']}", b"Altered notice content." if notice_mode == "wrong-bytes" else NOTICE)
        if extra:
            bundle.writestr(extra, b"unexpected")


class PreviewVersionTests(unittest.TestCase):
    def test_initial_version_uses_workspace_base(self):
        self.assertEqual(release.next_tag(None, ["feat: flight"], "0.1.0"), "v0.1.0-preview.1")

    def test_conventional_commit_precedence_and_scopes(self):
        for messages, expected in [
            (["docs: controls"], "v2.3.4-preview.3"),
            (["fix(save): preserve a missile"], "v2.3.5-preview.1"),
            (["perf: identity fast path"], "v2.3.5-preview.1"),
            (["fix: bug", "feat(market): finite stock"], "v2.4.0-preview.1"),
            (["feat!: replace save format"], "v3.0.0-preview.1"),
            (["refactor(core)!: remove legacy API"], "v3.0.0-preview.1"),
            (["feat: reader\n\nBREAKING CHANGE: remove old format"], "v3.0.0-preview.1"),
            (["fix: reader\n\nBREAKING-CHANGE: replace API"], "v3.0.0-preview.1"),
            (["docs: explain feat: and BREAKING CHANGE: syntax"], "v2.3.4-preview.3"),
        ]:
            with self.subTest(messages=messages):
                self.assertEqual(release.next_tag("v2.3.4-preview.2", messages, "0.1.0"), expected)

    def test_stable_or_unrelated_tag_cannot_be_version_baseline(self):
        for tag in ["v1.0.0", "other-preview", "v1.0.0-preview.0"]:
            with self.assertRaises(ValueError):
                release.next_tag(tag, [], "0.1.0")

    def test_retention_uses_publication_order_and_preserves_nonpreview_releases(self):
        def row(identifier, tag, date, prerelease=True, draft=False):
            return dict(id=identifier, tag_name=tag, published_at=date,
                        prerelease=prerelease, draft=draft)
        rows = [row(1, "v0.1.0-preview.1", "2026-11-10"),
                row(2, "v0.2.0-preview.1", "2026-11-11"),
                row(3, "v0.3.0-preview.1", "2026-11-12"),
                row(4, "v0.4.0-preview.1", "2026-11-13"),
                row(5, "v1.0.0", "2026-11-14", False),
                row(6, "unrelated", "2026-11-15"),
                row(7, "v0.5.0-preview.1", None, draft=True)]
        managed = release.previews(rows)
        self.assertEqual([r["id"] for r in managed[:3]], [4, 3, 2])
        self.assertEqual([r["id"] for r in managed[3:]], [1])

    def test_download_digest_mismatch_stops_publication(self):
        def download(*args):
            destination = Path(args[args.index("--dir") + 1])
            (destination / release.PACKAGE_FILES[0]).write_bytes(b"altered")
            return ""
        with patch.object(release, "run", side_effect=download):
            with self.assertRaisesRegex(ValueError, "Meridian-macos-arm64.zip"):
                release.verify_downloads("v0.1.0-preview.1", {release.PACKAGE_FILES[0]: "0" * 64})

    def test_downloads_all_match_before_success(self):
        def download(*args):
            destination = Path(args[args.index("--dir") + 1])
            (destination / release.PACKAGE_FILES[0]).write_bytes(b"qualified")
            return ""
        with tempfile.TemporaryDirectory() as temporary:
            artifact = Path(temporary) / "original.zip"
            artifact.write_bytes(b"qualified")
            with patch.object(release, "run", side_effect=download):
                release.verify_downloads("v0.1.0-preview.1", {release.PACKAGE_FILES[0]: release.digest(artifact)})


class PublicationOrderTests(unittest.TestCase):
    def exercise(self, failure=None, channel="preview"):
        stable = channel == "stable"
        events = []
        resuming = bool(failure and failure.startswith("resume-"))
        public_recovery = bool(failure and failure.startswith("public-"))
        retaining = resuming or public_recovery
        retrying = False
        draft = {}
        uploaded_hashes = {}
        tag_ref = None
        promotion_moved = False
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            package = root / "qualified"
            package.mkdir()
            for name in release.PACKAGE_FILES:
                (package / name).write_bytes(b"qualified")
            if stable:
                macos_package(package / release.PACKAGE_FILES[0])
            if failure != "windows-package":
                windows_package(package / release.PACKAGE_FILES[1])
            initial_hashes = {name: release.digest(package / name) for name in release.PACKAGE_FILES[:2]}
            for platform, name in zip(("macos", "windows"), release.PACKAGE_FILES[:2], strict=True):
                (package / f"{platform}-build.json").write_text(json.dumps({
                    "schema": 1, "platform": platform, "source": "a" * 40, "tree": "c" * 40,
                    "archiveSha256": release.digest(package / name),
                }))
            if failure == "receipt":
                (package / "windows-build.json").write_text("{}")
            args = argparse.Namespace(commit="a" * 40, package="qualified", plan=False,
                                      channel=channel, tag="v1.0.0" if stable else None)
            def api(path, *fields):
                nonlocal tag_ref, promotion_moved
                events.append(("api", path))
                if "/compare/" in path:
                    return {"status": "ahead"}
                if "/branches/" in path:
                    if promotion_moved or (failure == "superseded" and any(event[0] == "download-verified" for event in events)):
                        return {"commit": {"sha": "f" * 40}}
                    if public_recovery and retrying:
                        return {"commit": {"sha": "f" * 40}}
                    return {"commit": {"sha": "a" * 40}}
                if "/actions/workflows/release.yml/runs" in path:
                    return {"workflow_runs": [workflow_run(7, channel)]}
                if "/actions/workflows/ci.yml/runs" in path:
                    defer = failure == "main-recheck" or (resuming and not retrying)
                    if defer and any(event[0] == "download-verified" for event in events):
                        return {"workflow_runs": [workflow_run(8, "main", status="in_progress", conclusion=None)]}
                    return {"workflow_runs": [workflow_run(6, "main")]}
                if "/actions/runs/6/attempts/1/jobs" in path:
                    return {"jobs": successful_jobs(release.REQUIRED_CHECKS)}
                if "/actions/runs/7/attempts/1/jobs" in path:
                    return {"jobs": successful_jobs(release.REQUIRED_RELEASE_CHECKS)}
                if "/git/matching-refs/tags/" in path:
                    return [{"ref": tag_ref, "object": {"type": "tag", "sha": "b" * 40}}] if tag_ref else []
                if "/git/tags/" in path:
                    downloads = sum(event[0] == "download-verified" for event in events)
                    if failure == "promotion-after-ci" and downloads == 1:
                        promotion_moved = True
                    wrong_source = ((retrying and failure in {"resume-wrong-source", "public-wrong-source"})
                                    or (failure == "retag-before" and downloads >= 1)
                                    or (failure == "retag-after" and downloads >= 2))
                    target = "f" * 40 if wrong_source else "a" * 40
                    return {"tag": tag_ref.removeprefix("refs/tags/"), "object": {"type": "commit", "sha": target}}
                if path.endswith("/git/refs"):
                    tag_ref = next(field.removeprefix("ref=") for field in fields if field.startswith("ref="))
                    return {}
                if "/git/tags" in path:
                    return {"sha": "b" * 40}
                if "/releases/tags/" in path:
                    if public_recovery and not retrying and failure == "public-matching-receipt":
                        raise ValueError("receipt temporarily unavailable")
                    return dict(draft, html_url="https://example.test/release")
                return {}
            def run(*args):
                events.append(args)
                if args[:2] == ("git", "log"):
                    return "feat: flight\0"
                if args[:2] == ("git", "rev-parse"):
                    return "c" * 40
                if args[:2] == ("git", "show"):
                    return '[workspace.package]\nversion = "0.1.0"'
                if args[:3] == ("gh", "release", "create") and failure == "replace-staging":
                    for name in release.PACKAGE_FILES[:2]:
                        uploaded = next(Path(argument) for argument in args if Path(argument).name == name)
                        self.assertNotEqual(uploaded.parent, package)
                        self.assertEqual(release.digest(uploaded), initial_hashes[name])
                if args[:3] == ("gh", "release", "create"):
                    notes_index = args.index("--notes-file") + 1
                    assets = [Path(argument) for argument in args[notes_index + 1:]]
                    uploaded_hashes.update({asset.name: release.digest(asset) for asset in assets})
                    draft.update(tag_name=args[3], draft=True, prerelease=not stable,
                                 body=Path(args[notes_index]).read_text(),
                                 assets=[{"name": asset.name, "state": "uploaded",
                                          "digest": f"sha256:{uploaded_hashes[asset.name]}"} for asset in assets])
                if args[:3] == ("gh", "release", "upload"):
                    for path in map(Path, args[6:]):
                        self.assertNotIn(path.name, {asset["name"] for asset in draft["assets"]})
                        uploaded_hashes[path.name] = release.digest(path)
                        draft["assets"].append({"name": path.name, "state": "uploaded",
                                                "digest": f"sha256:{uploaded_hashes[path.name]}"})
                if args[:4] == ("gh", "api", "--method", "DELETE"):
                    asset_id = int(args[-1].rsplit("/", 1)[1])
                    asset = next(item for item in draft["assets"] if item.get("id") == asset_id)
                    self.assertEqual(asset["state"], "starter")
                    draft["assets"].remove(asset)
                if args[:3] == ("gh", "release", "edit"):
                    draft.update(draft=False, id=42, published_at="2026-12-27T18:00:00Z")
                if args[:3] == ("gh", "release", "delete"):
                    self.assertTrue((package / "release-receipt.json").is_file())
                return ""
            def verify(tag, expected):
                events.append(("download-verified", tag))
                if draft.get("draft") is False:
                    if failure == "metadata-notes-after":
                        draft["body"] = "edited notes during publication"
                    elif failure == "metadata-assets-after":
                        draft["assets"].append({"name": "unrelated.zip"})
                    elif failure == "metadata-channel-after":
                        draft["prerelease"] = stable
                elif failure == "metadata-notes-before":
                    draft["body"] = "edited notes before publication"
                elif failure == "metadata-bytes-before":
                    draft["assets"][0]["digest"] = "sha256:" + "f" * 64
                if (failure == "download" or (retrying and expected != uploaded_hashes)
                        or (public_recovery and draft.get("draft") is False and not retrying
                            and failure != "public-matching-receipt")):
                    raise ValueError("download mismatch")
            def signature(archive, *, require_arm64, source_notices, release_profile):
                self.assertTrue(require_arm64)
                self.assertEqual(source_notices, NOTICE_SOURCE)
                self.assertEqual(release_profile.parts[2], "Meridian Stable" if stable else "Meridian Preview")
                self.assertTrue(release_profile.parent.name.endswith("-" + "a" * 40))
                events.append(("signature-verified", archive))
                if failure == "signature":
                    raise ValueError("invalid signature")
                if failure == "replace-staging":
                    self.assertNotEqual(archive.parent, package)
                    self.assertEqual(release.digest(archive), initial_hashes[release.PACKAGE_FILES[0]])
                    for platform, name in zip(("macos", "windows"), release.PACKAGE_FILES[:2], strict=True):
                        staged = package / name
                        replacement = package / "replacement.zip"
                        replacement.write_bytes(b"unverified replacement")
                        replacement.replace(staged)
                        receipt = package / f"{platform}-build.json"
                        data = json.loads(receipt.read_text())
                        data["archiveSha256"] = release.digest(staged)
                        receipt.write_text(json.dumps(data))
            rows = [dict(id=i, tag_name=f"v0.0.1-preview.{i}", draft=False,
                         prerelease=True, published_at=f"2026-11-{10+i}") for i in range(1, 5)]
            if failure == "newer-stable":
                rows.append(dict(tag_name="v2.0.0", draft=False, prerelease=False))
            def list_releases():
                if not draft:
                    return []
                if failure == "newer-stable" or (not stable and not draft["draft"] and not retaining):
                    return [draft, *rows]
                return [draft]
            with patch.object(release, "STAGING_ROOT", root), \
                 patch.object(release, "STABLE_STAGING_ROOT", root), \
                 patch.object(release, "api", side_effect=api), \
                 patch.object(release, "run", side_effect=run), \
                 patch.object(release, "releases", side_effect=list_releases), \
                 patch.object(release, "verify_downloads", side_effect=verify), \
                 patch.object(release, "verify_macos", side_effect=signature), \
                 patch.object(release.preview12_policy, "_expected_source_notices", return_value=NOTICE_PINS), \
                 patch.object(release.preview12_policy, "_git_bytes", return_value=NOTICE), \
                 contextlib.redirect_stdout(io.StringIO()):
                if failure and failure != "replace-staging":
                    if failure == "stable-lock":
                        with release.stable_publication_lock(), self.assertRaisesRegex(ValueError, "holds the staging lock"):
                            release.publish(args)
                    else:
                        with self.assertRaises(ValueError):
                            release.publish(args)
                else:
                    release.publish(args)
                if retaining:
                    self.assertEqual(draft["draft"], resuming)
                    retrying = True
                    if failure == "resume-wrong-assets":
                        draft["assets"].append({"name": "unrelated.zip"})
                    if failure in {"resume-partial", "resume-starter", "resume-bad-starter"}:
                        absent = release.PACKAGE_FILES[1]
                        draft["assets"] = [asset for asset in draft["assets"] if asset["name"] != absent]
                        uploaded_hashes.pop(absent)
                        if failure.startswith("resume-") and failure != "resume-partial":
                            draft["assets"].append({"name": absent, "state": "starter", "id": 456,
                                                    "size": int(failure == "resume-bad-starter")})
                    if failure in {"resume-wrong-bytes", "public-wrong-bytes"}:
                        uploaded_hashes[release.PACKAGE_FILES[0]] = "0" * 64
                    if failure in {"resume-matching", "resume-partial", "resume-starter",
                                   "public-matching-download", "public-matching-receipt"}:
                        release.publish(args)
                        self.assertTrue((package / "release-receipt.json").is_file())
                    else:
                        with self.assertRaises(ValueError):
                            release.publish(args)
                        self.assertEqual(draft["draft"], resuming)
                        self.assertFalse((package / "release-receipt.json").exists())
            if failure and failure != "replace-staging" and not retaining:
                self.assertFalse((package / "release-receipt.json").exists())
            self.assertEqual((root / ".publication-lock").is_file(), stable)
        return events

    def test_publish_verifies_twice_and_saves_receipt_before_pruning(self):
        events = self.exercise()
        verifies = [i for i, event in enumerate(events) if event[0] == "download-verified"]
        edit = next(i for i, e in enumerate(events) if e[:3] == ("gh", "release", "edit"))
        deletion = next(i for i, e in enumerate(events) if e[:3] == ("gh", "release", "delete"))
        self.assertLess(verifies[0], edit)
        self.assertLess(edit, verifies[1])
        self.assertLess(verifies[1], deletion)
        pruned = [event for event in events if event[:3] == ("gh", "release", "delete")]
        self.assertEqual([event[3] for event in pruned], ["v0.0.1-preview.2", "v0.0.1-preview.1"])
        self.assertTrue(all("--cleanup-tag" in event for event in pruned))

    def test_stable_publication_uses_stable_promotion_and_does_not_prune_previews(self):
        events = self.exercise(channel="stable")
        create = next(event for event in events if event[:3] == ("gh", "release", "create"))
        edit = next(event for event in events if event[:3] == ("gh", "release", "edit"))
        self.assertIn("v1.0.0", create)
        self.assertNotIn("--prerelease", create)
        self.assertIn("--latest=true", edit)
        self.assertFalse(any(event[:3] == ("gh", "release", "delete") for event in events))
        self.assertTrue(any("branch=stable&event=push" in str(event) for event in events))

    def test_stable_upload_keeps_the_verified_snapshot_if_staging_changes(self):
        events = self.exercise("replace-staging", channel="stable")
        self.assertTrue(any(event[:3] == ("gh", "release", "create") for event in events))
        self.assertTrue(any(event[:3] == ("gh", "release", "edit") for event in events))

    def test_snapshot_without_posix_open_flags_preserves_binary_data_and_refuses_nonfiles(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "package.zip"
            destination = root / "snapshot"
            destination.mkdir()
            data = b"binary\r\n\x1a\x00payload"
            source.write_bytes(data)
            with patch.multiple(release.os, O_NOFOLLOW=0, O_NONBLOCK=0, create=True):
                copied = release.copy_package_input(source, destination)
                self.assertEqual(copied.read_bytes(), data)
                with self.assertRaisesRegex(ValueError, "must be a regular file"):
                    release.copy_package_input(destination, root)
                link = root / "linked.zip"
                try:
                    link.symlink_to(source)
                except (OSError, NotImplementedError):
                    return
                with self.assertRaisesRegex(ValueError, "must be a regular file"):
                    release.copy_package_input(link, destination)

    def test_bad_signature_creates_neither_tag_nor_release(self):
        events = self.exercise("signature")
        self.assertFalse(any("/git/tags" in str(e) for e in events))
        self.assertFalse(any(e[:2] == ("gh", "release") for e in events))

    def test_invalid_stable_package_receipt_prevents_draft_creation(self):
        events = self.exercise("receipt", channel="stable")
        self.assertFalse(any("/git/tags" in str(event) for event in events))

    def test_superseded_promotion_keeps_the_draft_private(self):
        events = self.exercise("superseded", channel="stable")
        self.assertTrue(any(event[:3] == ("gh", "release", "create") for event in events))
        self.assertFalse(any(event[:3] == ("gh", "release", "edit") for event in events))

    def test_newer_release_during_upload_keeps_stable_draft_private(self):
        events = self.exercise("newer-stable", channel="stable")
        self.assertTrue(any(e[:3] == ("gh", "release", "create") for e in events))
        self.assertFalse(any(e[:3] == ("gh", "release", "edit") for e in events))

    def test_windows_receipt_cannot_qualify_unusable_stable_archive(self):
        events = self.exercise("windows-package", channel="stable")
        self.assertFalse(any(event[0] == "api" and "/git/tags" in event[1] for event in events))
        self.assertFalse(any(event[:3] == ("gh", "release", "create") for event in events))

    def test_next_preview_rejects_a_build_receipt_bound_to_different_archive(self):
        events = self.exercise("receipt", channel="preview")
        self.assertFalse(any(event[:3] == ("gh", "release", "create") for event in events))

    def test_modern_release_notice_map_includes_both_mission_dependency_trees(self):
        dependencies = ("crates/meridian-missions/notices/luajit/LICENSE",
                        "crates/meridian-mission-content/notices/sha2/LICENSE-MIT")
        audio = release.preview12_policy.AUDIO_NOTICE_LOCATIONS
        missions = release.preview12_policy.MISSION_NOTICE_LOCATIONS
        paths = ("LICENSE", *dependencies, *audio, *missions)
        table = b"\0".join(f"100644 blob {'b' * 40}\t{name}".encode() for name in paths)
        def git(command, *args):
            return table if command == "ls-tree" else NOTICE
        with patch.object(release.preview12_policy, "_git_bytes", side_effect=git):
            modern = release.preview12_policy._expected_source_notices("a" * 40, modern_release=True)
            historical = release.preview12_policy._expected_source_notices("a" * 40)
        self.assertEqual(set(historical), {"LICENSE", *audio.values()})
        expected = {f"Dependency provenance/{hashlib.sha256(path.encode()).hexdigest()[:16]}-{Path(path).name}"
                    for path in dependencies}
        self.assertEqual(set(modern) - set(historical), expected | set(missions.values()))
        self.assertEqual(release.required_macos_notice_sources(modern), {*paths, "Cargo.lock"})
        with tempfile.TemporaryDirectory() as temporary:
            windows = Path(temporary) / "windows.zip"
            windows_package(windows)
            with self.assertRaisesRegex(ValueError, "incomplete or changed current Git source notice inventory"):
                release.verify_windows_archive(windows, *NOTICE_SOURCE[:2], modern)

    def test_modern_release_refuses_each_missing_audio_or_mission_source_in_git(self):
        audio = release.preview12_policy.AUDIO_NOTICE_LOCATIONS
        missions = release.preview12_policy.MISSION_NOTICE_LOCATIONS
        sources = audio | missions
        for missing in sources:
            paths = ("LICENSE", *(path for path in sources if path != missing))
            table = b"\0".join(f"100644 blob {'b' * 40}\t{path}".encode() for path in paths)
            def git(command, *args):
                return table if command == "ls-tree" else NOTICE
            with self.subTest(missing=missing), patch.object(release.preview12_policy, "_git_bytes", side_effect=git):
                kind = "audio" if missing in audio else "mission"
                with self.assertRaisesRegex(ValueError, f"Promoted Git tree lacks {kind} provenance: {missing}"):
                    release.preview12_policy._expected_source_notices("a" * 40, modern_release=True)

    def test_stable_windows_zip_integrity_and_contents(self):
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary) / "windows.zip"
            windows_package(archive)
            release.verify_windows_archive(archive, *NOTICE_SOURCE)
            original = archive.read_bytes()
            archive.write_bytes(original.replace(b"Unpack the complete archive", b"Changed the entire archive!", 1))
            with self.assertRaisesRegex(ValueError, "failed ZIP integrity"):
                release.verify_windows_archive(archive, *NOTICE_SOURCE)
            link = ZipInfo("Meridian/altered")
            link.create_system = 3
            link.external_attr = stat.S_IFLNK << 16
            for fixture, message in (
                ({"omit": "Launch Meridian.cmd"}, "Launch Meridian.cmd"),
                ({"extra": "launch meridian.cmd"}, "one top-level Launch Meridian.cmd"),
                ({"extra": "Elsewhere/LAUNCH MERIDIAN.CMD"}, "one top-level Launch Meridian.cmd"),
                ({"omit": "bin/meridian-desktop.exe"}, "missing required file"),
                ({"executable_machine": 0xAA64}, "not x64 PE32"),
                ({"extra": "Meridian/../outside.txt"}, "unsafe member"),
                ({"extra": "Meridian/BIN/extra.txt"}, "conflicting path spellings"),
                ({"extra": "Meridian/bin"}, "file as a directory"),
                ({"wrapper": "CON"}, "unsafe member"),
                ({"wrapper": "nul .txt"}, "unsafe member"),
                ({"extra": "Meridian/LPT³.log"}, "unsafe member"),
                ({"extra": "Meridian/invalid?.txt"}, "unsafe member"),
                ({"extra": "Meridian/assets./entry.txt"}, "unsafe member"),
                ({"extra": "Meridian/assets /entry.txt"}, "unsafe member"),
                ({"extra": "Meridian/control\x1f.txt"}, "unsafe member"),
                ({"extra": "Meridian/metadata/"}, "ZIP member type"),
                ({"launcher": WINDOWS_LAUNCHER.replace(b' "%~dp0saves-stable-test"', b'')}, "approved game command"),
                ({"launcher": b"exit /b 0\r\n" + WINDOWS_LAUNCHER}, "approved game command"),
                ({"launcher": WINDOWS_LAUNCHER + b"exit /b 0\r\n"}, "approved game command"),
                ({"extra": "Meridian/saves-stable-test/commander.meridian"}, "Private save"),
                ({"extra": "Meridian/saves-old/commander.meridian"}, "Private save"),
                ({"extra": "Meridian/old/session.lock"}, "Private save"),
                ({"extra": "Meridian/old/.save-12-0123456789abcdef.pending"}, "Private save"),
                ({"pe_invalid": "truncated"}, "invalid PE executable"),
                ({"pe_invalid": "characteristics"}, "invalid PE executable"),
                ({"pe_invalid": "out-of-bounds"}, "invalid PE executable"),
                ({"pe_invalid": "no-execute"}, "invalid PE executable"),
                ({"pe_invalid": "zero-alignment"}, "invalid PE executable"),
                ({"pe_invalid": "bad-file-alignment"}, "invalid PE executable"),
                ({"pe_invalid": "section-alignment"}, "invalid PE executable"),
                ({"pe_invalid": "raw-alignment"}, "invalid PE executable"),
                ({"pe_invalid": "virtual-overlap"}, "invalid PE executable"),
                ({"pe_invalid": "entry-in-file-padding"}, "invalid PE executable"),
                ({"pe_invalid": "entry-in-zero-fill"}, "invalid PE executable"),
                ({"extra": link}, "unsafe member"),
            ):
                with self.subTest(fixture=fixture), self.assertRaisesRegex(ValueError, message):
                    windows_package(archive, **fixture)
                    release.verify_windows_archive(archive, *NOTICE_SOURCE)

    def test_windows_archive_checks_expanded_and_inventory_limits_before_reading(self):
        with tempfile.TemporaryDirectory() as temporary:
            archive = Path(temporary) / "windows.zip"
            windows_package(archive)
            for owner, field, error in (
                (release.preview12_policy, "MAX_ENTRIES", "release archive limits"),
                (release.preview12_policy, "MAX_EXPANDED_BYTES", "release archive limits"),
                (release, "MAX_NOTICE_INVENTORY_BYTES", "source notice inventory exceeds"),
            ):
                with self.subTest(limit=field), patch.object(owner, field, 1), patch.object(ZipFile, "open") as read:
                    with self.assertRaisesRegex(ValueError, error):
                        release.verify_windows_archive(archive, *NOTICE_SOURCE)
                    read.assert_not_called()

    def test_release_archives_validate_notices_and_reject_private_payloads(self):
        def tool(executable, *arguments):
            if executable == "/usr/bin/ditto":
                with ZipFile(arguments[-2]) as package:
                    package.extractall(arguments[-1])
            return ""

        with tempfile.TemporaryDirectory() as temporary, patch.object(
            release.preview12_policy, "_git_bytes", return_value=NOTICE,
        ), patch.object(release, "run", side_effect=tool) as command, patch.object(
            release.subprocess, "run", return_value=argparse.Namespace(stderr="Authority=Developer ID Application: Test"),
        ):
            mac = Path(temporary) / "mac.zip"
            windows = Path(temporary) / "windows.zip"
            macos_package(mac)
            windows_package(windows)
            release.verify_macos(mac, source_notices=NOTICE_SOURCE)
            release.verify_windows_archive(windows, *NOTICE_SOURCE)
            for settings, message in (({"notice_mode": "malformed"}, "inventory differs"),
                                      ({"notice_mode": "wrong-bytes"}, "source notice"),
                                      ({"omit": "notices/LICENSE"}, "Missing stable source notice")):
                with self.subTest(settings=settings), self.assertRaisesRegex(ValueError, message):
                    windows_package(windows, **settings)
                    release.verify_windows_archive(windows, *NOTICE_SOURCE)
            for settings, message in (({"notice_mode": "missing"}, "invalid location"),
                                      ({"notice_mode": "wrong-bytes"}, "source notice"),
                                      ({"decoy": True}, "inside the signed app"),
                                      ({"extra": "Wrapper/saves-old/commander.meridian.bak"}, "Private save"),
                                      ({"extra": "Wrapper/Meridian.app/Contents/Resources/session.lock"}, "Private save"),
                                      ({"extra": "Wrapper/archive/.save-67-0123456789abcdef.pending"}, "Private save")):
                with self.subTest(settings=settings), self.assertRaisesRegex(ValueError, message):
                    macos_package(mac, **settings)
                    release.verify_macos(mac, source_notices=NOTICE_SOURCE)
            self.assertTrue(any(call.args[0] == release.CODESIGN for call in command.mock_calls))

    def test_next_preview_requires_both_audio_provenance_files_in_the_signed_app(self):
        audio = {"Original audio provenance/SOURCE-PROVENANCE.json": {
            "sourcePath": "crates/meridian-desktop/src/audio/source-provenance.json",
        }, "Original audio provenance/REFERENCE-WAVEFORMS.json": {
            "sourcePath": "crates/meridian-desktop/src/audio/fixtures/manifest.json",
        }}
        with tempfile.TemporaryDirectory() as temporary, patch.object(
            release.preview12_policy, "_git_bytes", return_value=NOTICE,
        ):
            archive = Path(temporary) / "mac.zip"
            macos_package(archive)
            with ZipFile(archive) as package:
                package.extractall(temporary)
            app = Path(temporary).resolve() / "Wrapper/Meridian.app"
            with self.assertRaisesRegex(ValueError, "audio/fixtures/manifest.json.*audio/source-provenance.json"):
                release.verify_macos_source_notices(app, *NOTICE_SOURCE[:2], NOTICE_PINS | audio)
            resources = app / "Contents/Resources"
            inventory_path = resources / "SOURCE-NOTICE-INVENTORY.json"
            inventory = json.loads(inventory_path.read_text())
            for pin in audio.values():
                source = pin["sourcePath"]
                destination = resources / "Notices" / source
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes(NOTICE)
                inventory["files"].append({"source": source, "path": destination.relative_to(app.parent).as_posix(),
                                           "bytes": len(NOTICE), "sha256": NOTICE_PINS["LICENSE"]["sha256"]})
            inventory_path.write_text(json.dumps(inventory))
            release.verify_macos_source_notices(app, *NOTICE_SOURCE[:2], NOTICE_PINS | audio)

    def test_required_fleet_notice_records_follow_actual_source_names(self):
        fleet = {
            "Fleet provenance/SH001/LICENSE": {"sourcePath": "assets/fleet/sh001/LICENSE"},
            "Fleet provenance/SH001/MANIFEST.json": {"sourcePath": "assets/fleet/sh001/MANIFEST.json"},
            "Fleet provenance/SH001/VISUAL-PROVENANCE.json": {"sourcePath": "assets/fleet/sh001/VISUAL-PROVENANCE.json"},
            "Fleet provenance/SH001/TEXTURE-SOURCE.json": {"sourcePath": "assets/fleet/sh001/TEXTURE-SOURCE.json"},
            "Fleet provenance/SH001/resource.toml": {"sourcePath": "assets/fleet/sh001/resource.toml"},
            "Fleet provenance/SH015/LICENSE": {"sourcePath": "assets/fleet/sh015/LICENSE"},
            "Fleet provenance/SH015/resource.toml": {"sourcePath": "assets/fleet/sh015/resource.toml"},
            "Fleet provenance/SH105/LICENSE": {"sourcePath": "assets/fleet/sh105/LICENSE"},
            "Fleet provenance/SH105/SOURCE-GEOMETRY.json": {"sourcePath": "assets/fleet/sh105/SOURCE-GEOMETRY.json"},
        }
        required = release.required_macos_notice_sources(NOTICE_PINS | fleet)
        self.assertNotIn("assets/fleet/sh001/resource.toml", required)
        self.assertEqual(required, {"Cargo.lock", "LICENSE", "assets/fleet/sh001/LICENSE",
                                    "assets/fleet/sh001/MANIFEST.json", "assets/fleet/sh001/VISUAL-PROVENANCE.json",
                                    "assets/fleet/sh001/TEXTURE-SOURCE.json", "assets/fleet/sh015/LICENSE",
                                    "assets/fleet/sh015/resource.toml", "assets/fleet/sh105/LICENSE",
                                    "assets/fleet/sh105/SOURCE-GEOMETRY.json"})
        with tempfile.TemporaryDirectory() as temporary, patch.object(
            release.preview12_policy, "_git_bytes", return_value=NOTICE,
        ):
            archive = Path(temporary) / "mac.zip"
            macos_package(archive)
            with ZipFile(archive) as package:
                package.extractall(temporary)
            app = Path(temporary).resolve() / "Wrapper/Meridian.app"
            with self.assertRaisesRegex(ValueError, "TEXTURE-SOURCE.json.*VISUAL-PROVENANCE.json.*sh015/resource.toml.*SOURCE-GEOMETRY.json"):
                release.verify_macos_source_notices(app, *NOTICE_SOURCE[:2], NOTICE_PINS | fleet)

    def test_dev_notices_include_current_fleet_audio_and_tracked_dependency_records(self):
        manifest_path = "crates/meridian-missions/notices/DEPENDENCIES.json"
        tracked = ("Cargo.lock", "LICENSE", "assets/fleet/sh001/LICENSE", "assets/fleet/sh001/VISUAL-PROVENANCE.json",
                   "assets/fleet/sh001/TEXTURE-SOURCE.json", "crates/meridian-desktop/src/audio/source-provenance.json",
                   "crates/meridian-desktop/src/audio/fixtures/manifest.json",
                   "crates/meridian-missions/notices/example/LICENSE", manifest_path,
                   *release.preview12_policy.MISSION_NOTICE_LOCATIONS)
        new_fleet = ("assets/fleet/sh015/LICENSE", "assets/fleet/sh015/resource.toml")
        new_notice = "crates/meridian-missions/notices/new-package/LICENSE"
        ignored = ("assets/fleet/sh001/engineering.json", "crates/meridian-missions/notices/local-backup.txt")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            for source in (*tracked, *new_fleet, *ignored, new_notice):
                path = root / source
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(source)
            manifest = {"dependencies": [{"notices": [{"file": "notices/new-package/LICENSE",
                                                       "sha256": hashlib.sha256(new_notice.encode()).hexdigest()}]}]}
            (root / manifest_path).write_text(json.dumps(manifest))
            destination = root / "package/Notices"
            recorded = ["\0".join(ignored[:1]).encode(), "\0".join(tracked).encode(), "\0".join(new_fleet).encode()]
            with patch("macos_dev_notices.subprocess.check_output", side_effect=recorded) as git:
                stage_notices(root, destination)
                self.assertEqual(git.call_args_list[2].args[0][-2:], ["--", "assets/fleet"])
            shipped = {*tracked, *new_fleet, new_notice}
            self.assertEqual({path.relative_to(destination).as_posix() for path in destination.rglob("*")
                              if path.is_file()}, shipped)
            self.assertTrue(all((destination / source).read_bytes() == (root / source).read_bytes() for source in shipped))
            for missing in ("assets/fleet/sh001/LICENSE", "crates/meridian-missions/notices/example/LICENSE",
                            "crates/meridian-desktop/src/audio/source-provenance.json"):
                (root / missing).unlink()
                with self.subTest(missing=missing), patch(
                    "macos_dev_notices.subprocess.check_output", side_effect=recorded,
                ), self.assertRaisesRegex(ValueError, missing):
                    stage_notices(root, root / "incomplete/Notices")
                self.assertFalse((root / "incomplete").exists())
                (root / missing).write_text(missing)
            (root / new_notice).write_text("different bytes")
            staged = [new_notice.encode(), *recorded[1:]]
            for paths in (recorded, staged):
                with patch("macos_dev_notices.subprocess.check_output", side_effect=paths), self.assertRaisesRegex(
                    ValueError, "differs from its local inventory",
                ):
                    stage_notices(root, root / "incomplete/Notices")
            (root / new_notice).unlink()
            with patch("macos_dev_notices.subprocess.check_output", side_effect=recorded), self.assertRaisesRegex(
                ValueError, "differs from its local inventory",
            ):
                stage_notices(root, root / "incomplete/Notices")

    def test_dev_notices_reject_staged_removal_of_mandatory_source_files(self):
        audio = "crates/meridian-desktop/src/audio/source-provenance.json"
        waveform = "crates/meridian-desktop/src/audio/fixtures/manifest.json"
        dependency = "crates/meridian-missions/notices/example/LICENSE"
        missions = release.preview12_policy.MISSION_NOTICE_LOCATIONS
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            subprocess.run(["git", "init", "-q", str(root)], check=True)
            for source in ("Cargo.lock", "LICENSE", audio, waveform, dependency, *missions):
                file_path = root / source
                file_path.parent.mkdir(parents=True, exist_ok=True)
                file_path.write_text(source)
            git = ["git", "-C", str(root)]
            subprocess.run([*git, "add", "--all"], check=True)
            subprocess.run([*git, "-c", "user.name=Notice Test", "-c", "user.email=test@example.com",
                            "commit", "-qm", "Track source notices", "--no-gpg-sign"], check=True)
            for source in (audio, waveform, dependency, *missions):
                subprocess.run([*git, "rm", "-q", "--", source], check=True)
                with self.subTest(source=source), self.assertRaisesRegex(ValueError, source):
                    stage_notices(root, root / "incomplete/Notices")
                self.assertFalse((root / "incomplete").exists())
                subprocess.run([*git, "restore", "--staged", "--worktree", "--", source], check=True)
            stage_notices(root, root / "ready/Notices")
            self.assertEqual((root / "ready/Notices" / audio).read_text(), audio)

    def test_active_stable_publisher_prevents_tag_and_draft_creation(self):
        events = self.exercise("stable-lock", channel="stable")
        self.assertFalse(any("/git/tags" in str(e) for e in events))
        self.assertFalse(any(e[:2] == ("gh", "release") for e in events))

    def test_stable_publication_lock_is_released_after_process_is_killed(self):
        child = """import sys
import time
from pathlib import Path
import preview_release as release
release.STABLE_STAGING_ROOT = Path(sys.argv[1])
with release.stable_publication_lock():
    print('ready', flush=True)
    time.sleep(15)
"""
        with tempfile.TemporaryDirectory() as temporary, patch.object(release, "STABLE_STAGING_ROOT", Path(temporary)):
            args = [sys.executable, "-B", "-c", child, temporary]
            with subprocess.Popen(args, cwd=Path(release.__file__).parent, text=True,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as owner:
                try:
                    self.assertEqual(owner.stdout.readline().strip(), "ready")
                    with self.assertRaisesRegex(ValueError, "holds the staging lock"), release.stable_publication_lock():
                        self.fail("Concurrent publisher acquired an occupied lock")
                finally:
                    owner.kill()
                    owner.communicate(timeout=5)
            self.assertTrue((Path(temporary) / ".publication-lock").is_file())
            with release.stable_publication_lock():
                pass

    def test_new_main_attempt_keeps_both_release_drafts_private(self):
        for channel in ("preview", "stable"):
            with self.subTest(channel=channel):
                events = self.exercise("main-recheck", channel=channel)
                self.assertTrue(any(e[:3] == ("gh", "release", "create") for e in events))
                self.assertFalse(any(e[:3] == ("gh", "release", "edit") for e in events))

    def test_interrupted_creation_reuses_only_the_exact_annotated_tag(self):
        commit = "a" * 40
        annotation = "b" * 40
        tag = "v1.0.0"
        ref = f"refs/tags/{tag}"
        sibling = {"ref": ref + "-preview.1", "object": {"type": "tag", "sha": "c" * 40}}
        events = []
        retained = []

        def api(path, *fields):
            if "/matching-refs/" in path:
                return [sibling, *retained]
            if path.endswith("/git/tags"):
                events.append("annotate")
                return {"sha": annotation}
            if path.endswith("/git/refs"):
                events.append("create ref")
                retained.append({"ref": ref, "object": {"type": "tag", "sha": annotation}})
                return {}
            self.assertTrue(path.endswith(f"/git/tags/{annotation}"))
            return {"tag": tag, "object": {"type": "commit", "sha": commit}}

        with patch.object(release, "api", side_effect=api), patch.object(
            release, "run", side_effect=[subprocess.CalledProcessError(1, "gh"), ""],
        ) as gh:
            files = [Path("mac.zip"), Path("win.zip")], Path("checksums"), Path("metadata"), Path("notes")
            with self.assertRaises(subprocess.CalledProcessError):
                release.create_draft(tag, commit, *files)
            release.create_draft(tag, commit, *files)
            self.assertEqual(events, ["annotate", "create ref"])
            self.assertEqual(gh.call_count, 2)
        for kind, target in (("commit", commit), ("tag", "d" * 40)):
            retained[:] = [{"ref": ref, "object": {"type": kind, "sha": annotation}}]
            with self.subTest(kind=kind, target=target), patch.object(release, "api", side_effect=[
                [sibling, *retained], {"tag": tag, "object": {"type": "commit", "sha": target}},
            ]), patch.object(release, "run") as gh:
                with self.assertRaises(ValueError):
                    release.create_draft(tag, commit, *files)
                gh.assert_not_called()

    def test_deferred_draft_can_resume_only_with_matching_tag_and_assets(self):
        for channel in ("preview", "stable"):
            for mode in ("matching", "partial", "starter", "bad-starter", "wrong-source", "wrong-assets", "wrong-bytes"):
                with self.subTest(channel=channel, mode=mode):
                    events = self.exercise(f"resume-{mode}", channel=channel)
                    operations = [event[2] for event in events if event[:2] == ("gh", "release")]
                    self.assertEqual(operations.count("create"), 1)
                    self.assertEqual(operations.count("edit"), int(mode in {"matching", "partial", "starter"}))
                    self.assertEqual(operations.count("upload"), int(mode in {"partial", "starter"}))
                    deletes = [event for event in events if event[:4] == ("gh", "api", "--method", "DELETE")]
                    self.assertEqual(len(deletes), int(mode == "starter"))
                    if mode in {"partial", "starter"}:
                        upload = next(event for event in events if event[:3] == ("gh", "release", "upload"))
                        self.assertEqual([Path(path).name for path in upload[6:]], [release.PACKAGE_FILES[1]])
                    tag_updates = [event for event in events if event[0] == "api" and event[1].endswith("/git/refs")]
                    self.assertEqual(len(tag_updates), 1)

    def test_tag_movement_blocks_publication_or_receipt_at_each_boundary(self):
        for channel in ("preview", "stable"):
            for when in ("before", "after"):
                with self.subTest(channel=channel, when=when):
                    events = self.exercise(f"retag-{when}", channel=channel)
                    operations = [event[2] for event in events if event[:2] == ("gh", "release")]
                    self.assertEqual(operations, ["create"] if when == "before" else ["create", "edit"])

    def test_promotion_movement_after_ci_and_tag_checks_leaves_draft_private(self):
        for channel in ("preview", "stable"):
            with self.subTest(channel=channel):
                events = self.exercise("promotion-after-ci", channel=channel)
                operations = [event[2] for event in events if event[:2] == ("gh", "release")]
                self.assertEqual(operations, ["create"])
                self.assertIn(f"/branches/{channel}", events[-1][1])

    def test_changed_release_metadata_blocks_publication_or_receipt(self):
        for channel in ("preview", "stable"):
            for mode in ("notes-before", "bytes-before", "notes-after", "assets-after", "channel-after"):
                with self.subTest(channel=channel, mode=mode):
                    events = self.exercise(f"metadata-{mode}", channel=channel)
                    operations = [event[2] for event in events if event[:2] == ("gh", "release")]
                    self.assertEqual(operations, ["create"] if mode.endswith("before") else ["create", "edit"])

    def test_public_stable_release_recovers_missing_receipt_without_republishing(self):
        for mode in ("matching-download", "matching-receipt", "wrong-source", "wrong-bytes"):
            with self.subTest(mode=mode):
                events = self.exercise(f"public-{mode}", channel="stable")
                operations = [event[2] for event in events if event[:2] == ("gh", "release")]
                self.assertEqual(operations, ["create", "edit"])
                release_tag_updates = [event for event in events
                                       if event[0] == "api" and event[1].endswith("/git/refs")]
                self.assertEqual(len(release_tag_updates), 1)

    def test_failed_download_does_not_publish_or_prune(self):
        events = self.exercise("download")
        self.assertFalse(any(e[:3] == ("gh", "release", "edit") for e in events))
        self.assertFalse(any(e[:3] == ("gh", "release", "delete") for e in events))


class InputBoundaryTests(unittest.TestCase):
    def test_commit_rejects_option_and_revision_injection(self):
        for value in ["--help", "a" * 40 + " --repo other/repo", "main", "a" * 39, "g" * 40]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                release.source_commit(value)
        self.assertEqual(release.source_commit("a" * 40), "a" * 40)

    def test_initial_version_rejects_file_content_used_as_cli_options(self):
        for value in ["--repo other/repo", "../../outside", "0.1.0\n--help"]:
            with self.assertRaises(ValueError):
                release.next_tag(None, [], value)

    def test_runner_rejects_unlisted_tools_and_keeps_argv_separate(self):
        with patch.object(release.subprocess, "check_output", return_value=" ok\n") as call:
            self.assertEqual(release.run("git", "log", "--format=%B%x00", "a" * 40), "ok")
            call.assert_called_once_with(["git", "log", "--format=%B%x00", "a" * 40], text=True)
        with self.assertRaises(ValueError):
            release.run("sh", "-c", "anything")

    def test_package_refuses_traversal_symlinks_missing_files_and_existing_receipt(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            package = root / "qualified"
            package.mkdir()
            for name in release.PACKAGE_FILES:
                (package / name).write_text("qualified")
            with patch.object(release, "STAGING_ROOT", root):
                files = release.package_files("qualified")
                self.assertEqual([p.name for p in files[:3]], list(release.PACKAGE_FILES))
                for token in [None, "../outside", "/absolute", "--help", "a/b", "UPPERCASE"]:
                    with self.subTest(token=token), self.assertRaises(ValueError):
                        release.package_files(token)
                alias = root / "staging-alias"
                alias.symlink_to(root, target_is_directory=True)
                with patch.object(release, "STAGING_ROOT", alias), self.assertRaises(ValueError):
                    release.package_files("qualified")
                (root / "link").symlink_to(package, target_is_directory=True)
                with self.assertRaises(ValueError):
                    release.package_files("link")
                notes = package / "RELEASE-NOTES.md"
                notes.unlink()
                with self.assertRaises(ValueError):
                    release.package_files("qualified")
                outside = root / "private.txt"
                outside.write_text("do not read or publish")
                notes.symlink_to(outside)
                with self.assertRaises(ValueError):
                    release.package_files("qualified")
                notes.unlink()
                notes.write_text("public release notes")
                (package / "release-receipt.json").write_text("prior receipt")
                with self.assertRaises(ValueError):
                    release.package_files("qualified")

    def test_download_names_cannot_traverse_or_become_options(self):
        with patch.object(release, "run"):
            for name in ["../private", "/absolute", "--help"]:
                with self.assertRaises(ValueError):
                    release.verify_downloads("v0.1.0-preview.1", {name: "0" * 64})

    def test_notes_are_written_as_data_to_fixed_metadata_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            notes = "../../outside\n--repo other/repo"
            checksums, metadata, full_notes = release.write_metadata(
                root, "v0.1.0-preview.1", "a" * 40, {release.PACKAGE_FILES[0]: "b" * 64}, notes)
            self.assertEqual({p.name for p in root.iterdir()},
                             {"SHA256SUMS.txt", "preview.json", "release-notes.md"})
            self.assertEqual(json.loads(metadata.read_text())["source"], "a" * 40)
            self.assertTrue(full_notes.read_text().startswith(notes))
            self.assertIn(release.PACKAGE_FILES[0], checksums.read_text())
            with self.assertRaises(FileExistsError):
                release.write_metadata(root, "v0.1.0-preview.1", "a" * 40, {}, notes)


class SignatureAndPlanningTests(unittest.TestCase):
    def test_macos_publication_requires_a_ticket_and_notarized_gatekeeper_identity(self):
        def extract(executable, *arguments):
            if executable == "/usr/bin/ditto":
                (Path(arguments[-1]) / "Meridian.app").mkdir()
            return ""

        policy = release.preview12_policy
        for output in (subprocess.CalledProcessError(1, policy.STAPLER),
                       "accepted\nsource=Developer ID", "accepted\nsource=Notarized Developer ID"):
            with self.subTest(output=output), patch.object(release, "run", side_effect=extract), patch.object(
                release.subprocess, "run", return_value=argparse.Namespace(
                    stderr=f"Authority=Developer ID Application: Test\nTeamIdentifier={policy.TEAM}",
                ),
            ), patch.object(policy, "_checked_output", side_effect=[output, output]) as approval, patch.object(release, "ZipFile"), patch.object(
                release, "verify_macos_launch_profile",
            ) as probe:
                if isinstance(output, subprocess.CalledProcessError):
                    with self.assertRaises(subprocess.CalledProcessError):
                        release.verify_macos(Path("archive.zip"), release_profile=Path("release/saves"))
                    probe.assert_not_called()
                elif "Notarized Developer ID" not in output:
                    with self.assertRaisesRegex(ValueError, "notarized Gatekeeper identity"):
                        release.verify_macos(Path("archive.zip"), release_profile=Path("release/saves"))
                    probe.assert_not_called()
                else:
                    release.verify_macos(Path("archive.zip"), release_profile=Path("release/saves"))
                    self.assertEqual([call.args[0] for call in approval.call_args_list], [policy.STAPLER, policy.GATEKEEPER])
                    probe.assert_called_once()

    def test_signature_checks_extracted_app_and_rejects_missing_multiple_and_adhoc(self):
        for count, identity, valid in [(0, "", False), (2, "", False),
                                       (1, "Signature=adhoc", False),
                                       (1, "Authority=Developer ID Application: Verified", True)]:
            def tool(*args):
                if args[0] == "/usr/bin/ditto":
                    for i in range(count):
                        (Path(args[-1]) / f"App{i}.app").mkdir()
                return ""
            with self.subTest(count=count, identity=identity), \
                 patch.object(release, "run", side_effect=tool) as invocation, \
                 patch.object(release.subprocess, "run", return_value=argparse.Namespace(stderr=identity)):
                if valid:
                    release.verify_macos(Path("qualified.zip"))
                    self.assertTrue(any(call.args[:4] == ("/usr/bin/codesign", "--verify", "--deep", "--strict")
                                        for call in invocation.call_args_list))
                else:
                    with self.assertRaises(ValueError):
                        release.verify_macos(Path("qualified.zip"))

    def test_macos_publication_refuses_another_team_before_running_the_launcher(self):
        def extract(executable, *arguments):
            if executable == "/usr/bin/ditto":
                (Path(arguments[-1]) / "Meridian.app").mkdir()
            return ""

        with patch.object(release, "run", side_effect=extract), patch.object(
            release.subprocess, "run", return_value=argparse.Namespace(
                stderr="Authority=Developer ID Application: Other\nTeamIdentifier=OTHERTEAM",
            ),
        ), patch.object(release, "ZipFile"), patch.object(release, "verify_macos_launch_profile") as probe:
            with self.assertRaisesRegex(ValueError, "Meridian Developer ID team"):
                release.verify_macos(Path("archive.zip"), release_profile=Path("release/saves"))
            probe.assert_not_called()

    def test_macos_rejects_an_arm64_library_in_place_of_an_executable(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "meridian-desktop"
            dylib = bytearray(MAC_EXECUTABLE_HEADER)
            struct.pack_into("<I", dylib, 12, 6)
            binary.write_bytes(dylib)
            with self.assertRaisesRegex(ValueError, "arm64 Mach-O executable"):
                release.verify_macos_executable(binary, ["arm64"])

            def extract(*arguments):
                self.assertEqual(arguments[2:5], ("-thin", "arm64", "-output"))
                Path(arguments[-1]).write_bytes(dylib)

            with patch.object(release, "run", side_effect=extract), self.assertRaisesRegex(ValueError, "arm64 Mach-O executable"):
                release.verify_macos_executable(binary, ["x86_64", "arm64"])

    def test_stable_macos_checks_both_signed_bundle_launcher_and_game_architecture(self):
        executables = {"LaunchMeridian", "meridian-desktop"}
        for wrong, no_exec in ((None, None), ("LaunchMeridian", None),
                               ("meridian-desktop", None), (None, "meridian-desktop")):
            with self.subTest(intel_only=wrong, non_executable=no_exec):
                def tool(*args):
                    if args[0] == "/usr/bin/ditto":
                        app = Path(args[-1]) / "Meridian.app/Contents"
                        (app / "MacOS").mkdir(parents=True)
                        (app / "Info.plist").write_bytes(plistlib.dumps({"CFBundleExecutable": "LaunchMeridian"}))
                        (app / "MacOS/LaunchMeridian").write_bytes(MAC_EXECUTABLE_HEADER + b"launcher")
                        (app / "MacOS/meridian-desktop").write_bytes(MAC_EXECUTABLE_HEADER + b"game")
                    if args[0] == release.LIPO:
                        return "x86_64" if Path(args[-1]).name == wrong else "arm64"
                    return ""
                with patch.object(release, "run", side_effect=tool) as command, patch.object(
                    release.subprocess, "run", return_value=argparse.Namespace(stderr="Authority=Developer ID Application: Verified"),
                ), patch.object(release.os, "access", side_effect=lambda p, mode: p.name != no_exec):
                    if no_exec:
                        with self.assertRaisesRegex(ValueError, f"not executable: {no_exec}"):
                            release.verify_macos(Path("qualified.zip"), require_arm64=True)
                    elif wrong is None:
                        release.verify_macos(Path("qualified.zip"), require_arm64=True)
                        checked = {Path(call.args[-1]).name for call in command.call_args_list if call.args[0] == release.LIPO}
                        self.assertEqual(checked, executables)
                    else:
                        with self.assertRaisesRegex(ValueError, f"requires arm64: {wrong}"):
                            release.verify_macos(Path("qualified.zip"), require_arm64=True)

    def test_macos_requires_the_separate_release_profile_launcher(self):
        for executable, launcher, error in (
            ("meridian-desktop", b"--save-dir\0", "separate LaunchMeridian"),
            ("LaunchMeridian", b"game", "duplicates the game executable"),
        ):
            with self.subTest(executable=executable, launcher=launcher), tempfile.TemporaryDirectory() as directory:
                app = Path(directory).resolve() / "Meridian.app"
                native = app / "Contents/MacOS"
                native.mkdir(parents=True)
                (native.parent / "Info.plist").write_bytes(plistlib.dumps({"CFBundleExecutable": executable}))
                for name, data in (("LaunchMeridian", launcher), ("meridian-desktop", b"game")):
                    (native / name).write_bytes(MAC_EXECUTABLE_HEADER + data)
                    (native / name).chmod(0o755)
                with patch.object(release, "run", return_value="arm64"), self.assertRaisesRegex(ValueError, error):
                    release.verify_macos_arm64(app)

    @unittest.skipUnless(sys.platform == "darwin" and platform.machine() == "arm64", "requires Apple silicon macOS")
    def test_macos_probe_rejects_an_older_release_profile(self):
        available = subprocess.run(["/usr/bin/sandbox-exec", "-p", "(version 1) (allow default)", "/usr/bin/true"],
                                   capture_output=True, check=False)
        if available.returncode:
            self.skipTest("macOS sandbox is unavailable inside this test environment")
        tag = "v0.15.0-preview.1"
        previous = release.macos_release_profile(tag, "a" * 40)
        candidate = release.macos_release_profile(tag, "b" * 40)
        code = f'''#include <mach-o/dyld.h>
            #include <stdio.h>
            #include <stdlib.h>
            #include <string.h>
            #include <unistd.h>
            int main(void) {{
                char profile[4096];
                snprintf(profile, sizeof profile, "%s/%s", getenv("HOME"), {json.dumps(str(previous))});
                char game[4096];
                uint32_t size = sizeof game;
                if (_NSGetExecutablePath(game, &size)) return 2;
                char *name = strrchr(game, '/') + 1;
                strcpy(name, "../Info.plist");
                FILE *plist = fopen(game, "r");
                char metadata[4096];
                if (!plist || !fgets(metadata, sizeof metadata, plist) || !strstr(metadata, "verified fixture")) return 3;
                fclose(plist);
                strcpy(name, "meridian-desktop");
                execl(game, "meridian-desktop", "--save-dir", profile, (char *)NULL);
                return 1;
            }}
        '''
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "Meridian.app"
            launcher = app / "Contents/MacOS/LaunchMeridian"
            launcher.parent.mkdir(parents=True)
            (app / "Contents/Info.plist").write_bytes(b"verified fixture\n")
            subprocess.run(["/usr/bin/clang", "-arch", "arm64", "-xc", "-", "-o", str(launcher)],
                           check=True, input=code.encode())
            release.verify_macos_launch_profile(app, previous)
            with self.assertRaisesRegex(ValueError, "required release save directory"):
                release.verify_macos_launch_profile(app, candidate)
            subprocess.run(["/usr/bin/clang", "-arch", "arm64", "-xc", "-", "-o", str(launcher)],
                           check=True, input=code.replace('execl(game,', 'execl("./meridian-desktop",').encode())
            with self.assertRaisesRegex(ValueError, "Isolated macOS launcher probe failed"):
                release.verify_macos_launch_profile(app, previous)

    def test_macos_probe_reports_a_sandbox_failure_before_comparing_arguments(self):
        refusal = subprocess.CompletedProcess([], 1, b"", b"sandbox_apply: Operation not permitted\n")
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "Meridian.app"
            launcher = app / "Contents/MacOS/LaunchMeridian"
            launcher.parent.mkdir(parents=True)
            (app / "Contents/Info.plist").write_bytes(b"verified fixture\n")
            launcher.write_bytes(b"launcher")
            with patch.object(release, "run"), patch.object(release.subprocess, "run", side_effect=[None, refusal]):
                with self.assertRaisesRegex(ValueError, "probe failed.*sandbox_apply: Operation not permitted"):
                    release.verify_macos_launch_profile(app, Path("profile"))

    def test_exact_checks_require_one_successful_main_run_and_sonar(self):
        commit = "a" * 40
        main_checks = ("Rust (macos-latest)", "Documentation", "Coverage reports", "SonarQube (main)")
        jobs = successful_jobs(main_checks)
        run = workflow_run(6, "main")
        unrelated = workflow_run(7, "preview")
        with patch.object(release, "api", side_effect=[{"workflow_runs": [unrelated, run]}, {"jobs": jobs}]) as api:
            release.verify_checks(commit)
            self.assertIn("/actions/runs/6/attempts/1/jobs", api.call_args.args[0])
        for selected in (jobs[:-1], jobs[:-1] + [dict(name=main_checks[-1], conclusion="skipped")]):
            with patch.object(release, "api", side_effect=[{"workflow_runs": [run]}, {"jobs": selected}]), \
                 self.assertRaises(ValueError):
                release.verify_checks(commit)
        with patch.object(release, "api", return_value={"workflow_runs": [unrelated]}), \
             self.assertRaises(ValueError):
            release.verify_checks(commit)

    def test_release_checks_bind_the_exact_promoted_branch_separately_from_main_ci(self):
        commit = "a" * 40
        branch = {"commit": {"sha": commit}}
        run = workflow_run(3, "stable")
        checks = ("Verify release source", "Windows Rust", "Windows Python",
                  "Linux Rust and native coverage / Native renderer coverage", "Release platform coverage")
        jobs = successful_jobs(checks)
        with patch.object(release, "api", side_effect=[branch, {"workflow_runs": [run]}, {"jobs": jobs}]) as api:
            release.verify_promotion(commit, "stable")
            self.assertIn("/actions/runs/3/attempts/1/jobs", api.call_args.args[0])
        for check in checks:
            other_jobs = [job for job in jobs if job["name"] != check]
            for selected in (other_jobs, other_jobs + [dict(name=check, conclusion="skipped")]):
                with self.subTest(check=check, returned_jobs=len(selected)), \
                     patch.object(release, "api", side_effect=[branch, {"workflow_runs": [run]}, {"jobs": selected}]), \
                     self.assertRaisesRegex(ValueError, "must pass release checks on stable"):
                    release.verify_promotion(commit, "stable")
        for changes in [{"head_branch": "preview"}, {"head_sha": "b" * 40},
                        {"event": "workflow_dispatch"}, {"conclusion": "failure"},
                        {"status": "in_progress"}]:
            previous = dict(run, **changes)
            with self.subTest(changes=changes), \
                 patch.object(release, "api", side_effect=[branch, {"workflow_runs": [previous]}]), \
                 self.assertRaises(ValueError):
                release.verify_promotion(commit, "stable")
        with patch.object(release, "api", return_value={"commit": {"sha": "b" * 40}}), \
             self.assertRaises(ValueError):
            release.verify_promotion(commit, "stable")

    def test_promotion_uses_fixed_github_endpoints_for_supported_channels(self):
        commit = "a" * 40
        branch = json.dumps({"commit": {"sha": commit}})
        repository = "repos/stephenlclarke/meridian"
        for channel in ("preview", "stable"):
            with self.subTest(channel=channel), patch.object(
                release.subprocess, "check_output", side_effect=[branch, '{"workflow_runs": []}'],
            ) as github, self.assertRaisesRegex(ValueError, "must pass release checks"):
                release.verify_promotion(commit, channel)
            self.assertEqual(github.call_args_list, [
                call(["gh", "api", f"{repository}/branches/{channel}"], text=True),
                call(["gh", "api", f"{repository}/actions/workflows/release.yml/runs"
                      f"?branch={channel}&event=push&per_page=100"], text=True),
            ])
        with patch.object(release.subprocess, "check_output") as github, \
             self.assertRaisesRegex(ValueError, "Release branch must be preview or stable"):
            release.verify_promotion(commit, "main")
        github.assert_not_called()

    def test_later_rerun_takes_precedence_over_higher_run_id(self):
        commit = "a" * 40
        for channel, verify, required, prefix in (
            ("main", lambda: release.verify_checks(commit), release.REQUIRED_CHECKS, []),
        ):
            older = workflow_run(8, channel, run_started_at=None,
                                 event="workflow_dispatch" if channel == "main" else "push")
            rerun = workflow_run(6, channel, run_attempt=2, run_started_at="2026-12-27T00:09:00Z")
            jobs = {"jobs": successful_jobs(required)}
            with self.subTest(channel=channel), \
                 patch.object(release, "api", side_effect=[*prefix, {"workflow_runs": [older, rerun]}, jobs]) as api:
                verify()
                self.assertIn("/actions/runs/6/attempts/2/jobs", api.call_args.args[0])
            for status, conclusion in (("queued", None), ("completed", "failure")):
                failed = dict(rerun, status=status, conclusion=conclusion)
                with self.subTest(channel=channel, status=status), \
                     patch.object(release, "api", side_effect=[*prefix, {"workflow_runs": [older, failed]}]) as api, \
                     self.assertRaises(ValueError):
                    verify()
                self.assertEqual(api.call_count, len(prefix) + 1)

    def test_release_uses_latest_push_even_after_an_older_successful_rerun(self):
        commit = "a" * 40
        older = workflow_run(6, "preview", run_attempt=2, run_started_at="2026-12-27T00:09:00Z")
        branch = {"commit": {"sha": commit}}
        for newer in (workflow_run(8, "preview", conclusion="failure"), workflow_run(8, "preview", head_sha="b" * 40)):
            with self.subTest(newer=newer), patch.object(
                release, "api", side_effect=[branch, {"workflow_runs": [older, newer]}],
            ) as api:
                with self.assertRaisesRegex(ValueError, "must pass release checks on preview"):
                    release.verify_promotion(commit, "preview")
                self.assertEqual(api.call_count, 2)
                self.assertNotIn("head_sha=", api.call_args.args[0])

    def test_reuses_only_completed_native_evidence_for_the_same_commit(self):
        commit = "a" * 40
        provider = workflow_run(6, "preview", path=".github/workflows/release.yml")
        jobs = {"jobs": successful_jobs(release.REQUIRED_RELEASE_CHECKS)}
        artifact = {"name": "release-platform-coverage-1", "expired": False, "id": 17}
        with patch.object(release, "api", side_effect=[{"workflow_runs": [provider]}, jobs,
                                                       {"artifacts": [artifact]}]) as api:
            self.assertEqual(release.reusable_release_evidence(commit, "stable"), (6, 17))
            self.assertIn(f"branch=preview&head_sha={commit}", api.call_args_list[0].args[0])
            self.assertNotIn("status=", api.call_args_list[0].args[0])
        for replies in (
            [{"workflow_runs": [dict(provider, head_sha="b" * 40)]}],
            [{"workflow_runs": [dict(provider, path=".github/workflows/ci.yml")]}],
            [{"workflow_runs": [provider]}, {"jobs": successful_jobs(release.REUSED_RELEASE_CHECKS)}],
            [{"workflow_runs": [provider]}, jobs, {"artifacts": [dict(artifact, expired=True)]}],
        ):
            with self.subTest(replies=replies), patch.object(release, "api", side_effect=replies):
                self.assertIsNone(release.reusable_release_evidence(commit, "stable"))

    def test_release_reuse_refuses_superseded_native_coverage(self):
        commit = "a" * 40
        old = workflow_run(6, "preview", path=".github/workflows/release.yml", run_attempt=2,
                           run_started_at="2026-12-27T01:00:00Z")
        for status, conclusion in (("completed", "failure"), ("queued", None), ("in_progress", None)):
            newer = workflow_run(8, "preview", path=old["path"], status=status, conclusion=conclusion)
            with self.subTest(status=status), patch.object(
                release, "api", side_effect=[{"workflow_runs": [old, newer]}],
            ) as api:
                self.assertIsNone(release.reusable_release_evidence(commit, "stable"))
                self.assertEqual(api.call_count, 1)

    def test_publish_reuse_requires_a_second_branch_native_provider(self):
        commit = "a" * 40
        branch = {"commit": {"sha": commit}}
        run = workflow_run(8, "stable")
        jobs = {"jobs": successful_jobs(release.REUSED_RELEASE_CHECKS)}
        for evidence in ((6, 17), None):
            with self.subTest(evidence=evidence), patch.object(
                release, "api", side_effect=[branch, {"workflow_runs": [run]}, jobs],
            ), patch.object(release, "verify_reused_release_evidence", side_effect=(
                None if evidence else ValueError("The promotion no longer has the exact native release evidence it reused")
            )) as check:
                if evidence:
                    release.verify_promotion(commit, "stable")
                else:
                    with self.assertRaisesRegex(ValueError, "no longer has the exact native release evidence"):
                        release.verify_promotion(commit, "stable")
                check.assert_called_once_with(8, 1, commit, "stable")

    def test_reused_receipt_pins_exact_release_run_and_artifact(self):
        commit = "a" * 40
        provider = workflow_run(6, "preview", path=".github/workflows/release.yml")

        def download(*args):
            self.assertEqual(args[0:4], ("gh", "run", "download", "8"))
            self.assertIn("release-native-reuse-2", args)
            destination = Path(args[args.index("--dir") + 1])
            receipt = {"revision": commit, "run": 6, "artifact": 17}
            (destination / "native-reuse.json").write_text(json.dumps(receipt), encoding="utf-8")

        newer = workflow_run(8, "preview", path=provider["path"], conclusion="failure")
        jobs = {"jobs": successful_jobs(release.REQUIRED_RELEASE_CHECKS)}
        for retained, providers in ((17, [provider]), (18, [provider]), (None, [provider]),
                                    (17, [provider, newer])):
            artifacts = {"artifacts": [{"name": "release-platform-coverage-1", "expired": False, "id": retained}]}
            with self.subTest(retained=retained, providers=providers), patch.object(
                release, "run", side_effect=download,
            ), patch.object(release, "api", side_effect=[{"workflow_runs": providers}, jobs, artifacts]) as api:
                if retained == 17 and providers == [provider]:
                    release.verify_reused_release_evidence(8, 2, commit, "stable")
                else:
                    with self.assertRaisesRegex(ValueError, "exact native release evidence"):
                        release.verify_reused_release_evidence(8, 2, commit, "stable")
                self.assertIn(f"branch=preview&head_sha={commit}", api.call_args_list[0].args[0])
                self.assertEqual(api.call_count, 3 if providers == [provider] else 1)

    def test_macos_rejects_ambiguous_members_before_extraction(self):
        cases = [(("Wrapper/App.app/Info.plist",) * 2, "Duplicate or case-colliding"),
                 (("Wrapper/App.app/Info.plist", "wrapper/App.app/Other.plist"), "Case-colliding"),
                 (("Wrapper/App.app/café", "Wrapper/App.app/cafe\u0301"), "Duplicate or case-colliding"),
                 (("Wrapper/App.app/parent", "Wrapper/App.app/parent/child"), "traverses a non-directory")]
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "mac.zip"
            for names, error in cases:
                with self.subTest(names=names), ZipFile(archive, "w") as package:
                    package.writestr(names[0], b"first")
                    notice = self.assertWarns(UserWarning) if names[0] == names[1] else contextlib.nullcontext()
                    with notice:
                        package.writestr(names[1], b"second")
                with patch.object(release, "run") as tools, self.assertRaisesRegex(ValueError, error):
                    release.verify_macos(archive, source_notices=NOTICE_SOURCE)
                tools.assert_not_called()

    def test_main_accepts_reused_pr_validation_only_with_a_passing_sonar_run(self):
        commit = "a" * 40
        run = workflow_run(6, "main")
        skipped = [dict(name=name, conclusion="skipped")
                   for name in release.REQUIRED_CHECKS - {"SonarQube (main)"}]
        for passing in (release.REUSED_MAIN_CHECKS, {"SonarQube (main)"}, {"Reuse PR validation"}):
            jobs = successful_jobs(passing) + skipped
            with self.subTest(passing=passing), patch.object(release, "api", side_effect=[
                {"workflow_runs": [run]}, {"jobs": jobs},
            ]):
                if passing == release.REUSED_MAIN_CHECKS:
                    release.verify_checks(commit)
                else:
                    with self.assertRaisesRegex(ValueError, "Exact-main CI and Sonar must pass"):
                        release.verify_checks(commit)

    def test_partial_rerun_uses_latest_result_for_each_required_job(self):
        commit = "a" * 40
        for channel, verify, required, rerun_job, prefix in (
            ("main", lambda: release.verify_checks(commit), release.REQUIRED_CHECKS, "SonarQube (main)", []),
            ("preview", lambda: release.verify_promotion(commit, "preview"), release.REQUIRED_RELEASE_CHECKS,
             "Windows Python", [{"commit": {"sha": commit}}]),
        ):
            rerun = workflow_run(6, channel, run_attempt=2)
            workflow = {"workflow_runs": [rerun]}
            earlier_jobs = successful_jobs(required - {rerun_job})
            prior_failure = dict(name=rerun_job, conclusion="failure")
            current = {"jobs": successful_jobs([rerun_job])}
            with self.subTest(channel=channel), patch.object(
                release, "api", side_effect=[*prefix, workflow, current, {"jobs": [*earlier_jobs, prior_failure]}],
            ) as api:
                verify()
                self.assertIn("/actions/runs/6/attempts/2/jobs", api.call_args_list[-2].args[0])
                self.assertIn("/actions/runs/6/attempts/1/jobs", api.call_args.args[0])
            for current_failure in ("failure", "skipped"):
                history = [{"jobs": []}] if channel == "preview" and current_failure == "skipped" else []
                with self.subTest(channel=channel, conclusion=current_failure), patch.object(
                    release, "api", side_effect=[*prefix, workflow,
                                                 {"jobs": [dict(name=rerun_job, conclusion=current_failure)]}, *history],
                ) as api, self.assertRaises(ValueError):
                    verify()
                self.assertEqual(api.call_count, len(prefix) + 2 + len(history))

    def test_stable_version_must_be_numeric_and_increase(self):
        commit = "a" * 40
        published = {"tag_name": "v1.2.0", "draft": False, "prerelease": False}
        with patch.object(release, "api", return_value={"status": "ahead"}), \
             patch.object(release, "releases", return_value=[published]):
            self.assertEqual(release.stable_plan(commit, "v1.2.1"), ("v1.2.1", []))
            for version in ["v01.2.0", "v1.2.0", "v1.0.0", "v2.0.0-preview.1"]:
                with self.subTest(version=version), self.assertRaises(ValueError):
                    release.stable_plan(commit, version)

    def test_api_and_paginated_releases_decode_structured_output(self):
        with patch.object(release, "run", return_value='{"sha":"abc"}'):
            self.assertEqual(release.api("path"), {"sha": "abc"})
        with patch.object(release, "run", return_value='[[{"id":1}],[{"id":2}]]'):
            self.assertEqual(release.releases(), [{"id": 1}, {"id": 2}])

    def test_plan_uses_validated_baseline_and_conventional_commits(self):
        previous = dict(tag_name="v0.1.0-preview.1", prerelease=True, draft=False,
                        published_at="2026-11-10", id=1)
        def api(path):
            return {"status": "ahead"} if "/compare/" in path else {"sha": "b" * 40}
        def command(*args):
            if args[1] == "log":
                return "feat: equipment\0"
            if args[1] == "show":
                return '[workspace.package]\nversion = "0.1.0"'
            return ""
        with patch.object(release, "api", side_effect=api), \
             patch.object(release, "releases", return_value=[previous]), \
             patch.object(release, "run", side_effect=command) as invocation:
            self.assertEqual(release.plan("a" * 40), ("v0.2.0-preview.1", []))
            self.assertIn(unittest.mock.call("git", "merge-base", "--is-ancestor", "b" * 40, "a" * 40),
                          invocation.call_args_list)
        for status in ["behind", "diverged"]:
            with patch.object(release, "api", return_value={"status": status}), self.assertRaises(ValueError):
                release.plan("a" * 40)
        for baseline in ["a" * 40, "--help"]:
            with patch.object(release, "api", side_effect=[{"status": "ahead"}, {"sha": baseline}]), \
                 patch.object(release, "releases", return_value=[previous]), \
                 patch.object(release, "run"), self.assertRaises(ValueError):
                release.plan("a" * 40)

    def test_cli_plan_does_not_read_packages_or_publish(self):
        with patch.object(release, "plan", return_value=("v0.1.0-preview.1", [])), \
             patch.object(release, "package_files") as packages, contextlib.redirect_stdout(io.StringIO()):
            release.main(["--commit", "a" * 40, "--plan"])
            packages.assert_not_called()
        with patch.object(release, "publish") as publish:
            release.main(["--commit", "a" * 40, "--package", "qualified"])
            self.assertEqual(publish.call_args.args[0].package, "qualified")


if __name__ == "__main__":
    unittest.main()
