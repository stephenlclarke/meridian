"""Reproduce a stock inspection package from one pinned, installed L337 ship resource."""
import argparse
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path
import re
import tomllib

from atomic_asset_output import replace_output
from import_goshawk_envelope_source import components

ROOT = Path(__file__).resolve().parents[1]


def mesh(model, start):
    parts = components(model)
    groups = [0] * len(model["vertices"])
    for group, indices in enumerate(parts, start):
        for index in indices:
            groups[index] = group
    return dict(vertices=model["vertices"], triangles=model["faces"], groups=groups), start + len(parts)


def definition(receipt):
    identity = receipt["id"]
    if not re.fullmatch(r"SH[0-9]{3}", identity):
        raise ValueError("Invalid original catalogue ID")
    folder = ROOT / "assets/fleet" / identity.lower()
    data = (folder / "resource.toml").read_bytes()
    if sha256(data).hexdigest() != receipt["resourceSHA256"]:
        raise ValueError("Changed registered ship resource")
    source = tomllib.loads(data.decode())
    if (source["id"], source["name"]) != (identity, receipt["name"]):
        raise ValueError("Crossed catalogue identity")
    high, low = source["design"], source["nativeDesign"]
    if high["materials"] != low["materials"]:
        raise ValueError("Original palettes differ")
    for model in (high, low):
        if model["license"] != "MIT" or model["appearanceLicense"] != "MIT":
            raise ValueError("Original artwork licence differs")
    detail, next_group = mesh(high, 0)
    native, _ = mesh(low, next_group)
    materials = []
    for material in high["materials"]:
        red, green, blue, alpha = material["colour"].to_bytes(4, "big")
        materials.append(dict(name=material["name"], rgb=[red, green, blue], alpha=alpha, emissive=material["emissive"]))
    package = dict(schema=2, id=identity, name=source["name"], metresPerUnit=float(Fraction(receipt["metresPerUnitExact"])),
                   roundingMetres=.02, detail=detail, native=native, materials=materials, faceMaterials=high["faceMaterials"],
                   nativeFaceMaterials=low["faceMaterials"], engineering=None, flight={"maxSpeed": None}, clearances=[],
                   provenance=receipt)
    if "faceTextures" in high:
        assets = [item["asset"] for item in high["textures"]]
        package["faceTextures"] = [dict(uv=row["uv"], texture=assets[row["texture"]] if row["texture"] >= 0 else None)
                                   for row in high["faceTextures"]]
    return package


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path, help="SOURCE.json beside the stock package")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    package = definition(json.loads(args.receipt.read_bytes()))
    data = (json.dumps(package, separators=(",", ":"), allow_nan=False) + "\n").encode()
    path = args.receipt.with_name(package["id"] + "-STUDIO.json")
    if args.check:
        if path.read_bytes() != data:
            raise ValueError("Changed registered inspection package")
    else:
        replace_output(path, data)


if __name__ == "__main__":
    main()
