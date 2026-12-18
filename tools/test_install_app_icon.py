"""Exercise icon staging for each supported macOS game bundle layout."""

import contextlib
import io
import plistlib
import runpy
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from atomic_asset_output import replace_output
from install_app_icon import ICON, install


class AppIconTests(unittest.TestCase):
    def setUp(self):
        folder = self.enterContext(tempfile.TemporaryDirectory())
        self.app = Path(folder) / "Meridian.app"
        self.contents = self.app / "Contents"
        self.binaries = self.contents / "MacOS"
        self.binaries.mkdir(parents=True)
        self.plist = self.contents / "Info.plist"

    def make_bundle(self, executable="meridian-desktop"):
        info = {
            "CFBundlePackageType": "APPL",
            "CFBundleExecutable": executable,
            "CFBundleIdentifier": "io.xyzzy.meridian",
        }
        self.plist.write_bytes(plistlib.dumps(info))
        (self.binaries / executable).write_bytes(b"executable fixture")
        return info

    def test_installs_icon_in_direct_and_launcher_bundles(self):
        for executable in ("meridian-desktop", "LaunchMeridian", "LaunchMedusa"):
            with self.subTest(executable=executable):
                info = self.make_bundle(executable)
                if executable != "meridian-desktop":
                    (self.binaries / "Meridian").write_bytes(b"game fixture")
                with patch.object(sys, "argv", ["install_app_icon.py", str(self.app)]):
                    runpy.run_module("install_app_icon", run_name="__main__")
                self.assertEqual(
                    plistlib.loads(self.plist.read_bytes()),
                    {**info, "CFBundleIconFile": ICON.name},
                )
                self.assertEqual(
                    (self.contents / "Resources" / ICON.name).read_bytes(),
                    ICON.read_bytes(),
                )

    def test_signed_bundle_is_refused_without_changing_plist(self):
        self.make_bundle()
        before = self.plist.read_bytes()
        (self.contents / "_CodeSignature").mkdir()
        with (
            patch.object(sys, "argv", ["install_app_icon.py", str(self.app)]),
            contextlib.redirect_stderr(io.StringIO()) as stderr,
            self.assertRaises(SystemExit) as exit_status,
        ):
            runpy.run_module("install_app_icon", run_name="__main__")
        self.assertEqual(exit_status.exception.code, 1)
        self.assertIn("before signing", stderr.getvalue())
        self.assertEqual(self.plist.read_bytes(), before)
        self.assertFalse((self.contents / "Resources").exists())

    def test_launchers_need_a_game_binary(self):
        self.make_bundle("LaunchMedusa")
        with self.assertRaisesRegex(ValueError, "behind its launcher"):
            install(self.app)
        (self.binaries / "LaunchMedusa").unlink()
        with self.assertRaisesRegex(ValueError, "bundle executable is missing"):
            install(self.app)

    def test_refuses_a_non_meridian_bundle_and_a_non_app_path(self):
        self.make_bundle("Unrelated")
        with self.assertRaisesRegex(ValueError, "Meridian desktop app executable"):
            install(self.app)
        with self.assertRaisesRegex(ValueError, "bundle directory"):
            install(self.app.with_suffix(".zip"))

    def test_preserves_binary_plist_with_a_uid(self):
        info = self.make_bundle()
        info["BuildMetadata"] = plistlib.UID(7)
        self.plist.write_bytes(plistlib.dumps(info, fmt=plistlib.FMT_BINARY))
        install(self.app)
        updated = self.plist.read_bytes()
        self.assertTrue(updated.startswith(b"bplist00"))
        self.assertEqual(plistlib.loads(updated), {**info, "CFBundleIconFile": ICON.name})

    def test_failed_plist_replacement_preserves_the_original_and_can_retry(self):
        self.make_bundle()
        before = self.plist.read_bytes()

        def fail_plist_update(path, data):
            if path == self.plist:
                raise OSError("Could not replace the staged plist")
            replace_output(path, data)

        with (
            patch("install_app_icon.replace_output", side_effect=fail_plist_update),
            self.assertRaisesRegex(OSError, "Could not replace"),
        ):
            install(self.app)
        self.assertEqual(self.plist.read_bytes(), before)
        install(self.app)
        self.assertEqual(plistlib.loads(self.plist.read_bytes())["CFBundleIconFile"], ICON.name)

    def test_refuses_a_valid_plist_that_is_not_a_dictionary(self):
        self.make_bundle()
        self.plist.write_bytes(plistlib.dumps(["bundle"]))
        with self.assertRaisesRegex(ValueError, "bundle plist dictionary"):
            install(self.app)

    def test_refuses_a_link_outside_the_bundle(self):
        self.make_bundle()
        outside = self.app.parent / "external-resources"
        outside.mkdir()
        try:
            (self.contents / "Resources").symlink_to(outside, target_is_directory=True)
        except (NotImplementedError, OSError):
            self.skipTest("Creating directory symlinks is unavailable")
        with self.assertRaisesRegex(ValueError, "resources inside the bundle"):
            install(self.app)
        self.assertEqual(list(outside.iterdir()), [])
