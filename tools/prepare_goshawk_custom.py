"""Stage and rebuild only the SH010 original geometry, ownership and visual."""

import argparse
from fractions import Fraction
import json
from pathlib import Path
import subprocess
import sys

from import_goshawk_envelope_source import partition_ranges

import original_hull_encoding as encoding
from original_hull_encoding import json_bytes, pin, require

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/fleet/sh010"
LEGACY_REVISION = "a11fe16924d87d06021816f9037952afcbac08db"
CONTRACT = "contract.toml"
NATIVE_SOURCE = "native-source.json"
PHYSICAL = "physical.json"
OWNERSHIP = "ownership.json"
PINS = {
    "resource.toml": ("Sources/L337Core/Resources/Ships/SH010.toml", "66f8a18a52854fad92f8c0b1cb76ef3d0b6f7405d6e8e66e944b1b9e63bb89d3"),
    CONTRACT: ("docs/fleet-design-v2/ships/SH010.toml", "755f776227dcb1d7816b5e426fbe239a98f0f9d1df46fc1ebdbd90c5b15e5983"),
    NATIVE_SOURCE: ("Sources/L337Core/Resources/OriginalFleetShowroomModels/SH010.json", "6b2fcf012eaf7cea3bede3f95679c80dd74517f39cffc8a6356ea173070cfced"),
    "native-export-manifest.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/manifest.json", "118b05757dc54096faa15dd79801f38999b87fe9424f1b3513133ead94f71971"),
    PHYSICAL: ("Sources/L337Core/Resources/OriginalFleetPhysical/SH010.json", "30aba17c31f65a5d1bcb9a29455f45bb876628ce5906d4af5cf16f249d2a79a6"),
    OWNERSHIP: ("docs/milestones/fleet-physical/creator-ownership-records/SH010.json", "5b3b4ff988a01b91e592fd73b048b2af8712c40b071406402def30b62f312bf9"),
    "LICENSE": ("LICENSE", "033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766"),
}
DESIGN_SHA = "3e131707177a4b934ad969dc62da49963adf9aa6a71985e6dcf21c8ba9dd179c"
SCALE = Fraction(15_000_000, 1_644_589)
COUNTS = ((2104, 3532, 169), (568, 1012, 31))
MAGIC = b"MSH010V1"
VISUAL_MAGIC = b"SH010VZ1"
MANIFEST_SHA = "211b24b5c673607092be3d83c7868a6b423be2c463bb159c35b53c3422a460f7"


def authenticated(inputs):
    resource, ownership, engineering = encoding.authenticate(
        inputs, PINS, hull="SH010", name="Goshawk Mk II Custom",
        design_sha=DESIGN_SHA, scale=SCALE, speed="40.0",
    )
    return resource, ownership, engineering


def custom_partition():
    detailed, native, names = partition_ranges()
    for side, d, n in (("left", 2072, 536), ("right", 2088, 552)):
        for suffix, offset in (("upright", 0), ("longitudinal-member", 8)):
            piece = len(names)
            names.append(f"{side}-lower-mount-{suffix}")
            for table, start in ((detailed, d + offset), (native, n + offset)):
                require(all(i not in table for i in range(start, start + 8)), "Overlapping mount membership")
                table.update((i, piece) for i in range(start, start + 8))
    require(len(names) == 73, "Wrong number of local supports")
    return detailed, native, names


def stage_variant(model, owner, expected, pieces):
    return encoding.stage_variant(model, owner, expected, pieces, palette="forest-silver", scale=SCALE)


def build(inputs):
    resource, owner, engineering = authenticated(inputs)
    supports = custom_partition()
    names = supports[2]
    encoded, bounds = encoding.encode_hull(
        resource, owner, supports, counts=COUNTS, scale=SCALE, palette="forest-silver",
        magic=MAGIC, visual_magic=VISUAL_MAGIC, length=30,
    )
    shared_textures = encoding.textures(resource, ROOT)
    manifest = {
        "id": "SH010", "legacyRevision": LEGACY_REVISION,
        "originalDesignSHA256": DESIGN_SHA,
        "metresPerSourceUnit": str(SCALE), "axes": "+Z forward, +Y up; original origin",
        "detailed": {"vertices": COUNTS[0][0], "faces": COUNTS[0][1], "components": COUNTS[0][2], "boundsMetres": bounds[:2]},
        "nativeCandidate": {"vertices": COUNTS[1][0], "faces": COUNTS[1][1], "components": COUNTS[1][2], "boundsMetres": bounds[2:], "exactFaceLimit": 512},
        "physicalAuthority": {"status": engineering["status"], "dryMassKg": engineering["dryMassKilograms"], "sha256": pin(inputs[PHYSICAL])["sha256"]},
        "collision": {"pieces": len(names), "roundingMetres": 0.02,
                      "scope": "Convex local supports enclose both source meshes. Service wells are bridged locally; the central forebody channel is tested separately. Native qualification and ordinary placement pending."},
        "legacyInputs": {n: {"path": p, **pin(inputs[n])} for n, (p, _) in PINS.items()},
        "encoded": {name: pin(data) for name, data in encoded.items()},
        "sharedTextures": shared_textures,
    }
    encoded["MANIFEST.json"] = json_bytes(manifest)
    require(pin(encoded["MANIFEST.json"])["sha256"] == MANIFEST_SHA, "Changed approved SH010 manifest encoding")
    return encoded


def main():
    require(sys.flags.optimize == 0, "SH010 preparation requires assertions in the original partition helper")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-repo", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.check:
        inputs = {name: (ASSETS / name).read_bytes() for name in PINS}
    else:
        if args.legacy_repo is None:
            parser.error("--legacy-repo is required to stage the immutable originals")
        repo = args.legacy_repo.resolve(strict=True)
        inputs = {
            name: subprocess.check_output(
                ["git", "cat-file", "blob", f"{LEGACY_REVISION}:{path}"], cwd=repo
            )
            for name, (path, _) in PINS.items()
        }
    outputs = {**inputs, **build(inputs)}
    if args.check:
        for name, blob in outputs.items():
            require((ASSETS / name).read_bytes() == blob, f"Changed SH010 encoded asset: {name}")
    else:
        ASSETS.mkdir(parents=True, exist_ok=True)
        for name, blob in outputs.items():
            (ASSETS / name).write_bytes(blob)
    print(f"SH010 original detailed/native geometry, creator ownership and 73 local supports verified ({len(outputs)} assets)")


if __name__ == "__main__":
    main()
