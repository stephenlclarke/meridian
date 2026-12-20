"""Exercise the frozen Medusa source, its renderer and package boundaries."""

import ctypes
import importlib.util
import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import call, patch

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
AUTHORING = ROOT / "assets/branding"
SPEC = importlib.util.spec_from_file_location(
    "medusa_branding", AUTHORING / "render.py"
)
BRANDING = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(BRANDING)
MANIFEST = json.loads(BRANDING.MANIFEST.read_text())
COMPILER = os.environ.get("MERIDIAN_BRANDING_CLANGXX") or shutil.which("clang++") or shutil.which("c++")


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
            raw = directory / "medusa.rgba"
            source = directory / "medusa-source.png"
            image = directory / "meridian.png"
            iconset = directory / "Meridian.iconset"
            sizes_and_names = [
                ("16x16", "icon_16x16.png"),
                ("32x32", "icon_16x16@2x.png"),
                ("32x32", "icon_32x32.png"),
                ("64x64", "icon_32x32@2x.png"),
                ("128x128", "icon_128x128.png"),
                ("256x256", "icon_128x128@2x.png"),
                ("256x256", "icon_256x256.png"),
                ("512x512", "icon_256x256@2x.png"),
                ("512x512", "icon_512x512.png"),
                ("1024x1024", "icon_512x512@2x.png"),
            ]
            self.assertEqual(
                run.call_args_list,
                [
                    call(
                        "magick",
                        "-size",
                        "1536x1536",
                        "-depth",
                        "8",
                        f"RGBA:{raw}",
                        "-resize",
                        "1254x1254",
                        f"PNG32:{source}",
                    ),
                    call(
                        "magick",
                        source,
                        "-resize",
                        "1024x1024",
                        "-strip",
                        f"PNG32:{image}",
                    ),
                    call(
                        "magick",
                        image,
                        "-resize",
                        "64x64",
                        "-depth",
                        "8",
                        f"RGBA:{directory / 'meridian-window.rgba'}",
                    ),
                    *(
                        call(
                            "magick", image, "-resize", size, f"PNG32:{iconset / name}"
                        )
                        for size, name in sizes_and_names
                    ),
                    call(
                        "iconutil",
                        "-c",
                        "icns",
                        iconset,
                        "-o",
                        directory / "meridian.icns",
                    ),
                    call(
                        "magick",
                        image,
                        "-define",
                        "icon:auto-resize=256,64,48,32,16",
                        directory / "meridian.ico",
                    ),
                    call(
                        compiler,
                        "/fo",
                        directory / "meridian.res",
                        "meridian.rc",
                        cwd=directory,
                    ),
                ],
            )
            self.assertEqual(
                (directory / "meridian.rc").read_text(), '1 ICON "meridian.ico"\n'
            )

    def check_native_triangle_guard(self, library):
        draw = ctypes.CDLL(str(library)).medusa_raster
        draw.restype = None
        draw.argtypes = [ctypes.c_int] * 2 + [ctypes.c_void_p] * 5
        # The line crosses pixel centres, so skipping the area guard would
        # run the inner loop with invalid barycentric weights.
        vertices = np.array([(0, 0, 0.25), (2, 2, 0.25), (1, 1, 0.25)], dtype=np.float32)
        faces = np.array([(0, 1, 2)], dtype=np.intc)
        hits = np.zeros((2, 2), dtype=np.intc)
        depth = np.zeros((2, 2), dtype=np.float32)
        weights = np.full((2, 2, 2), 77, dtype=np.float32)
        buffers = (vertices, faces, hits, depth, weights)

        draw(2, 1, *(buffer.ctypes.data for buffer in buffers))
        np.testing.assert_array_equal(hits, np.full((2, 2), -1))
        self.assertTrue(np.isneginf(depth).all())
        np.testing.assert_array_equal(weights, np.full((2, 2, 2), 77))

        vertices[1:, :2] = [(2, 0), (0, 2)]
        draw(2, 1, *(buffer.ctypes.data for buffer in buffers))
        self.assertEqual(hits[0, 0], 0)
        self.assertEqual(depth[0, 0], 0.25)
        np.testing.assert_array_equal(weights[0, 0], (0.25, 0.25))

    @unittest.skipUnless(
        COMPILER and sys.platform != "win32", "POSIX C++ compiler required"
    )
    def test_native_renderer_and_verified_output_publication(self):
        run_compiler = BRANDING.run
        verify = BRANDING.verify

        def build_raster(_command, *args):
            directory = os.environ.get("MERIDIAN_BRANDING_COVERAGE_DIR")
            if directory is None:
                run_compiler(COMPILER, *args)
                self.check_native_triangle_guard(args[-1])
                return
            self.assertEqual(args[-2], "-o")
            run_compiler(COMPILER, "-fprofile-instr-generate", "-fcoverage-mapping", *args)
            shutil.copyfile(args[-1], Path(directory) / "raster.instrumented")
            self.check_native_triangle_guard(args[-1])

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

        def assemble_corrupt_package(directory, raw, compiler):
            assemble_at_platform_boundary(directory, raw, compiler)
            path = directory / "meridian.res"
            data = path.read_bytes()
            path.write_bytes(bytes([data[0] ^ 1]) + data[1:])

        # Use the production raster and shaders. Platform encoders have a separate Mac byte replay.
        with tempfile.TemporaryDirectory() as scratch:
            output = Path(scratch) / "verified"
            with (
                patch.object(BRANDING, "run", side_effect=build_raster),
                patch.object(
                    BRANDING, "package", side_effect=assemble_at_platform_boundary
                ) as package_outputs,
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
                        (output / name).read_bytes(),
                        (ROOT / entry["path"]).read_bytes(),
                    )

                rejected = Path(scratch) / "rejected"
                package_outputs.side_effect = assemble_corrupt_package
                with self.assertRaisesRegex(ValueError, "meridian.res"):
                    BRANDING.main([str(rejected), "--llvm-rc", sys.executable])
                self.assertFalse(rejected.exists())


if __name__ == "__main__":
    unittest.main()
