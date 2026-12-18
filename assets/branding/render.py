"""Reproduce the Medusa branding from the repository's frozen SH171 design."""

import argparse
import ctypes
import gzip
import hashlib
import json
import subprocess
import tempfile
import tomllib
from pathlib import Path

import numpy as np
from scipy.ndimage import distance_transform_edt, gaussian_filter
from scipy.spatial.transform import Rotation

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent / "fleet/sh171/resource.toml.gz"
MANIFEST = HERE / "manifest.json"


def run(*args, cwd=None):
    subprocess.run(args, cwd=cwd, check=True)


def read_mesh(source, expected):
    data = gzip.decompress(source.read_bytes())
    verify(data, expected, source.name)
    design = tomllib.loads(data.decode())["design"]
    material = np.asarray(design["faceMaterials"], dtype=np.uint8)
    solid = material != 6
    triangles = np.asarray(design["faces"], dtype=np.int32)[solid]
    used = np.unique(triangles)
    vertices = np.asarray(design["vertices"], dtype=np.float32)
    return (
        vertices[used],
        np.searchsorted(used, triangles).astype(np.int32),
        material[solid],
    )


def verify(data, expected, label):
    if (
        len(data) != expected["bytes"]
        or hashlib.sha256(data).hexdigest() != expected["sha256"]
    ):
        raise ValueError(f"Branding content does not match the manifest: {label}")


def raster(draw, faces, points, size):
    pixels = np.ascontiguousarray(points, dtype=np.float32)
    hits = np.empty((size, size), dtype=np.int32)
    depth = np.empty((size, size), dtype=np.float32)
    weights = np.empty((size, size, 2), dtype=np.float32)
    draw(
        size,
        size,
        len(faces),
        pixels.ctypes.data,
        faces.ctypes.data,
        hits.ctypes.data,
        depth.ctypes.data,
        weights.ctypes.data,
    )
    return hits, depth, weights


def norm(a):
    return a / np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), 1e-8)


def srgb(x):
    return np.clip(1.055 * np.maximum(x, 0) ** (1 / 2.4) - 0.055, 0, 1)


def smoothspan(x, low, high):
    x = np.clip((x - low) / (high - low), 0, 1)
    return x * x * (3 - 2 * x)


def panels(x, y, pitch):
    row = np.floor(y / (pitch * 0.71))
    stagger = (row % 2) * 0.47
    v = (y / (pitch * 0.71)) % 1
    u = (x / pitch + stagger) % 1
    edge_x = np.minimum(u, 1 - u)
    edge_y = np.minimum(v, 1 - v)
    edge = np.minimum(edge_x, edge_y * 0.71)
    seam = 1 - smoothspan(edge, 0.012, 0.028)
    shine = smoothspan(edge, 0.022, 0.035) * (1 - smoothspan(edge, 0.039, 0.058))
    tone = ((np.floor(x / pitch + stagger) * 17 + row * 11) % 13 - 6) / 160
    fastener_x = np.minimum(np.abs(u - 0.085), np.abs(u - 0.915))
    fastener_y = np.minimum(np.abs(v - 0.12), np.abs(v - 0.88)) * 0.71
    d = np.sqrt(fastener_x**2 + fastener_y**2)
    fastener = 1 - smoothspan(d, 0.011, 0.023)
    return seam, shine, tone, fastener


def material_detail(position, normals, metal):
    pitch = np.where(metal, 26.0, 19.0)
    x, y, z = position.T
    slope = np.abs(normals)
    # Blend three anchored projections so edge treatment follows curved surfaces.
    weights = slope**6
    weights /= np.maximum(weights.sum(axis=1, keepdims=True), 1e-8)
    maps = np.stack(
        [
            panels(z + 0.12 * y, y, pitch),
            panels(x + 0.14 * z, z, pitch),
            panels(x + 0.10 * y, y, pitch),
        ],
        axis=-1,
    )
    return tuple((maps * weights).sum(axis=-1))


def render(points, faces, materials, draw, angles):
    size = 1536
    yy, xx = np.mgrid[:size, :size].astype(np.float32)
    tile_dist = (
        np.hypot(
            np.maximum(np.abs(xx + 0.5 - size / 2) - size * 0.277, 0),
            np.maximum(np.abs(yy + 0.5 - size / 2) - size * 0.277, 0),
        )
        - size * 0.184
    )
    alpha = np.clip(0.5 - tile_dist, 0, 1)
    halo = np.exp(
        -(
            ((xx - size * 0.51) / (size * 0.36)) ** 2
            + ((yy - size * 0.43) / (size * 0.39)) ** 2
        )
        * 2.5
    )
    backdrop = np.array([9.0, 13.0, 23.0], np.float32)[None, None, :] + halo[
        :, :, None
    ] * np.array([17.0, 28.0, 42.0], np.float32)
    camera = Rotation.from_euler("xyz", angles).as_matrix().astype(np.float32)
    xyz = points @ camera.T
    xyz[:, 1] *= -1
    low, high = xyz[:, :2].min(axis=0), xyz[:, :2].max(axis=0)
    scale = (size * 0.81) / (high[0] - low[0])
    xyz[:, :2] = (xyz[:, :2] - (low + high) / 2) * scale + np.array(
        [size * 0.50, size * 0.495], np.float32
    )
    hit, depth, bary = raster(draw, faces, xyz, size)
    mask = hit >= 0
    indices = hit[mask]
    face = faces[indices]
    w = bary[mask]
    w = np.column_stack((1 - w.sum(axis=-1), w))
    mesh_normals = np.zeros_like(points)
    tris = points[faces]
    normals = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    for corner in range(3):
        np.add.at(mesh_normals, faces[:, corner], normals)
    mesh_normals = norm(mesh_normals)
    local_normal = norm((mesh_normals[face] * w[:, :, None]).sum(axis=1))
    view_normal = local_normal @ camera.T
    view_normal[:, 1] *= -1
    rear = view_normal[:, 2] < 0
    view_normal[rear] *= -1
    position = (points[face] * w[:, :, None]).sum(axis=1)
    mat = materials[indices]
    pearl = np.isin(mat, [0, 2, 4])
    seam, shine, shift, fastener = material_detail(position, local_normal, pearl)
    colour = (
        np.array(
            [
                [188, 183, 170],
                [12, 73, 76],
                [167, 144, 115],
                [13, 41, 47],
                [198, 205, 197],
                [23, 105, 108],
            ],
            np.float32,
        )[mat]
        / 255.0
    )
    colour = colour**2.2
    n = view_normal
    z0 = depth[mask]
    ambient_shadow = np.zeros(len(z0), np.float32)
    for dist in (7, 17, 33):
        proximity = np.zeros(len(z0), np.float32)
        for axis in (0, 1):
            for direction in (-1, 1):
                sample = np.roll(depth, dist * direction, axis=axis)[mask]
                separation = sample - z0
                occ = smoothspan(separation, 2.5, 19) * (
                    1 - smoothspan(separation, 45, 78)
                )
                proximity += occ
        ambient_shadow += proximity / (12 if dist < 20 else 19)
    ambient_shadow = np.minimum(ambient_shadow, 0.58)
    colour *= (
        (1 - 0.49 * seam - 0.25 * fastener + 1.9 * shift) * (1 - 0.56 * ambient_shadow)
    )[:, None]
    out = colour * np.array([0.17, 0.20, 0.27], np.float32)
    v = np.array([0.0, 0.0, 1.0], np.float32)
    for direction, lamp, intensity, specular, power in [
        ([-0.50, -0.72, 0.58], [1.0, 0.91, 0.76], 0.74, 0.53, 28),
        ([0.58, 0.32, 0.42], [0.64, 0.80, 1.0], 0.28, 0.19, 35),
        ([-0.44, -0.65, -0.31], [1.0, 0.57, 0.22], 0.19, 0.58, 20),
        ([0.45, -0.12, -0.85], [0.35, 0.66, 0.84], 0.11, 0.28, 28),
    ]:
        direction = norm(np.asarray(direction, np.float32))
        diffuse = np.maximum(0, n @ direction)
        gloss = np.maximum(0, n @ norm(direction + v)) ** power
        rim = (1 - n[:, 2]) ** 2.7
        warm = direction[2] < 0
        out += np.asarray(lamp, np.float32) * (
            colour * diffuse[:, None] * intensity
            + (gloss * (rim if warm else 1) * specular)[:, None]
            * (0.35 + colour * 0.65)
        )
    # Metallic bevels and fastener heads are material relief, with no changes to the mesh.
    glow = shine * (
        0.014 + 0.073 * np.maximum(0, n @ norm(np.array([-0.6, -0.7, 0.6], np.float32)))
    )
    out += np.array([0.98, 0.88, 0.69], np.float32) * (glow + 0.013 * fastener)[:, None]
    direction = norm(np.array([-0.43, -0.79, -0.22], np.float32))
    rim = (1 - n[:, 2]) ** 3
    gold = np.maximum(0, n @ direction) ** 2 * rim
    out += gold[:, None] * np.array([1.03, 0.385, 0.095], np.float32)
    reflection = 2 * n * n[:, 2, None] - v
    strip = np.exp(
        -(((reflection[:, 0] + 0.29) / 0.71) ** 2)
        - ((reflection[:, 1] + 0.46) / 0.18) ** 2
    )
    cool_strip = np.exp(
        -(((reflection[:, 0] - 0.70) / 0.23) ** 2)
        - ((reflection[:, 1] - 0.24) / 0.68) ** 2
    )
    out += ((strip * 0.21 + cool_strip * 0.075) * (1 - 0.75 * seam))[
        :, None
    ] * np.array([0.94, 0.87, 0.79], np.float32)
    brushing = (
        np.sin(position[:, 2] * 11.2 + position[:, 1] * 2.5)
        + np.sin(position[:, 2] * 3.9)
    ) / 2
    out *= 1 + 0.022 * brushing[:, None]
    # Evoke the warm bounce of the reference lighting without an added light trail.
    halo_strength = gaussian_filter(mask.astype(np.float32), sigma=21)
    backdrop += halo_strength[:, :, None] * np.array([9.0, 4.5, 2.5], np.float32)
    metallic = srgb(out) * 255.0
    edge = distance_transform_edt(mask)[mask]
    lit = np.maximum(0, n @ norm(np.array([-0.60, -0.79, 0.07], np.float32)))
    amber = np.clip(
        0.70
        * lit**1.8
        * np.exp(-(edge - 1) / 3.7)
        * (1 - n[:, 2]) ** 0.7
        * (1 - 0.6 * ambient_shadow),
        0,
        0.55,
    )
    backdrop[mask] = (
        metallic * (1 - amber[:, None])
        + np.array([255.0, 177.0, 93.0]) * amber[:, None]
    )
    rgb = np.uint8(np.clip(backdrop + 0.5, 0, 255))
    rgba = np.dstack((rgb, np.uint8(np.clip(alpha * 255 + 0.5, 0, 255))))
    rgba[rgba[:, :, 3] == 0, :3] = 0
    return rgba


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new directory for verified outputs")
    parser.add_argument(
        "--llvm-rc", default="llvm-rc", help="path to the LLVM resource compiler"
    )
    args = parser.parse_args()
    manifest = json.loads(MANIFEST.read_text())
    points, faces, materials = read_mesh(SOURCE, manifest["source"])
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
        package(directory, raw, args.llvm_rc)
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
