"""Reproduce the Medusa branding from the repository's frozen SH171 design."""

import argparse
import ctypes
import gzip
import hashlib
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MANIFEST = HERE / "manifest.json"


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


def verify(data, expected, label):
    if (
        len(data) != expected["bytes"]
        or hashlib.sha256(data).hexdigest() != expected["sha256"]
    ):
        raise ValueError(f"Branding content does not match the manifest: {label}")


def package(directory, raw, llvm_rc):
    source = directory / "medusa-source.png"
    image = directory / "meridian.png"
    iconset = directory / "Meridian.iconset"
    iconset.mkdir()
    run(
        "magick",
        "-size",
        "1536x1536",
        "-depth",
        "8",
        f"RGBA:{raw}",
        "-resize",
        "1254x1254",
        f"PNG32:{source}",
    )
    run("magick", source, "-resize", "1024x1024", "-strip", f"PNG32:{image}")
    run(
        "magick",
        image,
        "-resize",
        "64x64",
        "-depth",
        "8",
        f"RGBA:{directory / 'meridian-window.rgba'}",
    )
    for size in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            icon = iconset / f"icon_{size}x{size}{suffix}.png"
            width = size * scale
            run("magick", image, "-resize", f"{width}x{width}", f"PNG32:{icon}")
    run("iconutil", "-c", "icns", iconset, "-o", directory / "meridian.icns")
    run(
        "magick",
        image,
        "-define",
        "icon:auto-resize=256,64,48,32,16",
        directory / "meridian.ico",
    )
    (directory / "meridian.rc").write_text('1 ICON "meridian.ico"\n')
    run(llvm_rc, "/fo", directory / "meridian.res", "meridian.rc", cwd=directory)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "output", nargs="?", type=Path, help="new directory for verified outputs"
    )
    parser.add_argument(
        "--verify",
        action="store_true",
        help="verify the shipped files without rendering",
    )
    parser.add_argument(
        "--llvm-rc", default="llvm-rc", help="path to the LLVM resource compiler"
    )
    args = parser.parse_args(argv)
    manifest = json.loads(MANIFEST.read_text())
    if args.verify == (args.output is not None):
        parser.error("Choose either --verify or a new output directory.")

    source = manifest["source"]
    mesh = gzip.decompress((ROOT / source["localInput"]).read_bytes())
    verify(mesh, source, source["localInput"])
    if args.verify:
        for expected in manifest["outputs"].values():
            path = expected["path"]
            verify((ROOT / path).read_bytes(), expected, path)
        print(
            f"Verified the frozen SH171 mesh and {len(manifest['outputs'])} shipped icons"
        )
        return

    llvm_rc = shutil.which(args.llvm_rc)
    if llvm_rc is None:
        parser.error(f"LLVM resource compiler is unavailable: {args.llvm_rc}")

    from artwork import read_mesh, render

    points, faces, materials = read_mesh(mesh)
    with tempfile.TemporaryDirectory(prefix="medusa-branding-") as scratch:
        directory = Path(scratch)
        library = directory / "raster.dylib"
        run("clang++", "-O3", "-shared", "-fPIC", HERE / "raster.cpp", "-o", library)
        draw = ctypes.CDLL(str(library)).medusa_raster
        draw.restype = None
        draw.argtypes = [ctypes.c_int] * 3 + [ctypes.c_void_p] * 5
        raw = directory / "medusa.rgba"
        render(points, faces, materials, draw, manifest["cameraEulerRadians"]).tofile(
            raw
        )
        verify(raw.read_bytes(), manifest["render"], raw.name)
        package(directory, raw, Path(llvm_rc).absolute())
        outputs = {}
        for name, expected in manifest["outputs"].items():
            data = (directory / name).read_bytes()
            verify(data, expected, name)
            outputs[name] = data
        args.output.mkdir()
        for name, data in outputs.items():
            (args.output / name).write_bytes(data)
    print(f"Verified all {len(outputs)} branding outputs in {args.output}")


if __name__ == "__main__":
    main()
