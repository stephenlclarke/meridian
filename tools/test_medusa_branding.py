"""Exercise the frozen Medusa source, its renderer and package boundaries."""

import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
AUTHORING = ROOT / "assets/branding"
SPEC = importlib.util.spec_from_file_location(
    "medusa_branding", AUTHORING / "render.py"
)
BRANDING = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BRANDING)
MANIFEST = json.loads(BRANDING.MANIFEST.read_text())
COMPILER = shutil.which("clang++") or shutil.which("c++")


class MedusaBrandingTests(unittest.TestCase):
    def test_repository_icons_and_mesh_match_the_pins(self):
        BRANDING.main(["--verify"])
        entry = MANIFEST["outputs"]["meridian.png"]
        data = (ROOT / entry["path"]).read_bytes()
        with self.assertRaisesRegex(ValueError, "meridian.png"):
            BRANDING.verify(bytes([data[0] ^ 1]) + data[1:], entry, "meridian.png")

    def test_packaging_requests_expected_icon_formats(self):
        with tempfile.TemporaryDirectory() as scratch:
            directory = Path(scratch)
            compiler = directory / "llvm-rc"
            with patch.object(BRANDING, "run") as run:
                BRANDING.package(directory, directory / "medusa.rgba", compiler)
            magick = [
                call.args for call in run.call_args_list if call.args[0] == "magick"
            ]
            sizes = [
                call[call.index("-resize") + 1] for call in magick if "-resize" in call
            ]
            self.assertEqual(
                sizes,
                [
                    "1254x1254",
                    "1024x1024",
                    "64x64",
                    "16x16",
                    "32x32",
                    "32x32",
                    "64x64",
                    "128x128",
                    "256x256",
                    "256x256",
                    "512x512",
                    "512x512",
                    "1024x1024",
                ],
            )
            run.assert_any_call(
                "iconutil",
                "-c",
                "icns",
                directory / "Meridian.iconset",
                "-o",
                directory / "meridian.icns",
            )
            run.assert_any_call(
                "magick",
                directory / "meridian.png",
                "-define",
                "icon:auto-resize=256,64,48,32,16",
                directory / "meridian.ico",
            )
            run.assert_any_call(
                compiler,
                "/fo",
                directory / "meridian.res",
                "meridian.rc",
                cwd=directory,
            )
            self.assertEqual(
                (directory / "meridian.rc").read_text(), '1 ICON "meridian.ico"\n'
            )

    @unittest.skipUnless(
        COMPILER and sys.platform != "win32", "POSIX C++ compiler required"
    )
    def test_native_renderer_and_verified_output_publication(self):
        run_compiler = BRANDING.run
        verify = BRANDING.verify

        def check_pixels(data, expected, label):
            if label != "medusa.rgba":
                verify(data, expected, label)
                return
            self.assertEqual(len(data), expected["bytes"])
            pixels = np.frombuffer(data, dtype=np.uint8).reshape((1536, 1536, 4))
            np.testing.assert_array_equal(pixels[0, 0], (0, 0, 0, 0))
            np.testing.assert_allclose(pixels[768, 768], (113, 120, 126, 255), atol=2)
            np.testing.assert_allclose(pixels[500, 1160], (120, 116, 107, 255), atol=2)
            np.testing.assert_allclose(pixels[1400, 760], (9, 14, 24, 255), atol=2)

        def assemble_at_platform_boundary(directory, raw, compiler):
            self.assertTrue(raw.is_file())
            self.assertTrue(compiler.is_absolute())
            for name, entry in MANIFEST["outputs"].items():
                shutil.copyfile(ROOT / entry["path"], directory / name)

        # Use the production raster and shaders. Platform encoders have a separate Mac byte replay.
        with tempfile.TemporaryDirectory() as scratch:
            output = Path(scratch) / "verified"
            with (
                patch.object(
                    BRANDING,
                    "run",
                    side_effect=lambda _command, *args: run_compiler(COMPILER, *args),
                ),
                patch.object(
                    BRANDING, "package", side_effect=assemble_at_platform_boundary
                ),
                patch.object(BRANDING, "verify", side_effect=check_pixels) as checked,
                patch.object(sys, "path", [str(AUTHORING), *sys.path]),
            ):
                BRANDING.main([str(output), "--llvm-rc", sys.executable])
            self.assertEqual(
                [
                    call.args[1]
                    for call in checked.call_args_list
                    if call.args[2] == "medusa.rgba"
                ],
                [MANIFEST["render"]],
            )
            for name, entry in MANIFEST["outputs"].items():
                self.assertEqual(
                    (output / name).read_bytes(), (ROOT / entry["path"]).read_bytes()
                )


if __name__ == "__main__":
    unittest.main()
