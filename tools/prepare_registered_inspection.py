"""Reproduce a stock inspection package from one pinned, installed L337 ship resource."""
import argparse
from fractions import Fraction
from hashlib import sha256
import json
from pathlib import Path
import re
import tomllib

from atomic_asset_output import checked_directory, checked_file, replace_output
from import_goshawk_envelope_source import components

ROOT = Path(__file__).resolve().parents[1]
REGISTERED_RECEIPTS = {
    "SH002": "integration/sh002-gyrfalcon-assault/SOURCE.json",
    "SH003": "integration/sh003-gyrfalcon-command/SOURCE.json",
    "SH004": "integration/sh004-gyrfalcon-patrol/SOURCE.json",
    "SH005": "integration/sh005-bison/SOURCE.json",
    "SH006": "integration/sh006-bison-mk-ii/SOURCE.json",
    "SH007": "integration/sh007-impala-voyager/SOURCE.json",
    "SH011": "integration/sh011-goshawk-scout/SOURCE.json",
    "SH024": "integration/sh024-peregrine-mk-iv/SOURCE.json",
    "SH028": "integration/sh028-lion-citadel/SOURCE.json",
    "SH034": "integration/sh034-frog-station/SOURCE.json",
    "SH102": "integration/sh102-dhole-haven/SOURCE.json",
}


def mesh(model, start):
    parts = components(model)
    groups = [0] * len(model["vertices"])
    for group, indices in enumerate(parts, start):
        for index in indices:
            groups[index] = group
    return {"vertices": model["vertices"], "triangles": model["faces"], "groups": groups}, start + len(parts)


def definition(receipt):
    identity = receipt["id"]
    if not re.fullmatch(r"SH\d{3}", identity, flags=re.ASCII):
        raise ValueError("Invalid original catalogue ID")
    folder = checked_directory(ROOT / "assets/fleet" / identity.lower())
    resource = checked_file(folder / "resource.toml")
    data = resource.read_bytes()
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
        materials.append({"name": material["name"], "rgb": [red, green, blue], "alpha": alpha, "emissive": material["emissive"]})
    package = {"schema": 2, "id": identity, "name": source["name"], "metresPerUnit": float(Fraction(receipt["metresPerUnitExact"])),
                   "roundingMetres": .02, "detail": detail, "native": native, "materials": materials, "faceMaterials": high["faceMaterials"],
                   "nativeFaceMaterials": low["faceMaterials"], "engineering": None, "flight": {"maxSpeed": None}, "clearances": [],
                   "provenance": receipt}
    if "faceTextures" in high:
        assets = [item["asset"] for item in high["textures"]]
        package["faceTextures"] = [{"uv": row["uv"], "texture": assets[row["texture"]] if row["texture"] >= 0 else None}
                                   for row in high["faceTextures"]]
    return package


def checked_receipt(selected):
    selection = selected.absolute()
    if ".." in selection.parts:
        raise ValueError("Receipt path must not contain parent components")
    for identity, relative in REGISTERED_RECEIPTS.items():
        canonical = ROOT / relative
        if selection == canonical:
            checked_directory(canonical.parent)
            receipt = checked_file(canonical)
            if receipt.is_file():
                return identity, receipt
    raise ValueError("Choose a stock SOURCE.json receipt registered with this producer")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path, help="bundled SOURCE.json beside the stock package under integration/")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    identity, receipt_path = checked_receipt(args.receipt)
    receipt = json.loads(receipt_path.read_bytes())
    if not isinstance(receipt, dict) or receipt.get("id") != identity:
        raise ValueError("Receipt identity differs from its integration directory")
    path = checked_file(receipt_path.with_name(identity + "-STUDIO.json"))
    package = definition(receipt)
    data = (json.dumps(package, separators=(",", ":"), allow_nan=False) + "\n").encode()
    if args.check:
        if path.read_bytes() != data:
            raise ValueError("Changed registered inspection package")
    else:
        replace_output(path, data)


if __name__ == "__main__":
    main()
