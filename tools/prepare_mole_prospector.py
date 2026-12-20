"""Authenticate and pack the original Mole Prospector with source-owned local supports."""

from collections import Counter
from fractions import Fraction
from pathlib import Path


import original_hull_encoding as encoding
from original_hull_encoding import json_bytes, pin, require

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/fleet/sh017"
LEGACY_REVISION = "a11fe16924d87d06021816f9037952afcbac08db"
PINS = {
    "resource.toml": ("Sources/L337Core/Resources/Ships/SH017.toml", "1a31ae1c3827227f79d7fa826d69c6970d34806400d9ab642d0db0f1ddcd2fb6"),
    "contract.toml": ("docs/fleet-design-v2/ships/SH017.toml", "c31408f9cbf0e76af47c583fcf084080addb1d8e84970cc0168d7c065bae385a"),
    "native-source.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/SH017.json", "fc85a8cf974366ce38285485feda72e6399eed36506e019e7341f8905188f622"),
    "native-export-manifest.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/manifest.json", "118b05757dc54096faa15dd79801f38999b87fe9424f1b3513133ead94f71971"),
    "physical.json": ("Sources/L337Core/Resources/OriginalFleetPhysical/SH017.json", "1e63f301befca35e4b3a118075a247f6c9a228a623fb8b8a04b2043351a70e64"),
    "ownership.json": ("docs/milestones/fleet-physical/creator-ownership-records/SH017.json", "f1f7dde5ea9df700c825b1ac9f1405eee63b02327225a12f0afab2350927d48b"),
    "LICENSE": ("LICENSE", "033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766"),
}
DESIGN_SHA = "2a5efee25247b09a861d5112c7d070685b1f9aa2892143505fca28332fb2d4f3"
MANIFEST_SHA = "72ee0f8388143e63e8cec7d6ddaffae4cd4296240856cf891ecd2a3b115949c2"
SCALE = Fraction(920000, 56367)
COUNTS = ((6760, 12836, 179), (616, 1100, 33))
PIECE_COUNT = 83
MAGIC = b"MSH017V1"
VISUAL_MAGIC = b"SH017VZ1"


def authenticated(inputs):
    return encoding.authenticate(
        inputs, PINS, hull="SH017", name="Mole Prospector",
        design_sha=DESIGN_SHA, scale=SCALE, speed="29.0",
    )


def boring_head_label(part, model, ordinary, last_collar_z):
    name = part["name"]
    pts = model["vertices"][part["vertexStart"]:part["vertexStart"]+part["vertexCount"]]
    xs = [p[0] for p in pts]
    require(max(xs)<0 or min(xs)>0, "Boring-head side crosses the original center")
    side = "negative X" if max(xs)<0 else "positive X"
    label = f"{name} ({side})"
    ordinal = ordinary[label]
    ordinary[label] += 1
    if name == "boring head collar":
        z = min(p[2] for p in pts)
        require(side not in last_collar_z or last_collar_z[side] < z, "Changed axial collar order")
        last_collar_z[side] = z
        return f"{label} axial {ordinal}"
    require(ordinal == 0, f"Duplicate side-local structure: {label}")
    return label


def local_piece_names(parts, variant, model):
    """Keep the two boring heads and each axial collar independently owned."""
    ordinary = Counter()
    last_collar_z = {}
    for part in parts:
        name = part["name"]
        if "/service-well-" in name:
            yield f'{variant}: {name.split("/recess-service-strut-",1)[0]}'
        elif name in {"boring-head structural support", "boring head", "boring head collar"}:
            yield boring_head_label(part, model, ordinary, last_collar_z)
        else:
            require(ordinary[name] == 0, f"Unresolved repeated creator name: {name}")
            ordinary[name] += 1
            yield name
    for side in ("negative X","positive X"):
        require(ordinary[f"boring-head structural support ({side})"] == ordinary[f"boring head ({side})"] == 1, "Missing source-side head")
        require(ordinary[f"boring head collar ({side})"] == (4 if variant == "detailed" else 0), "Changed source collar count")


def partition(resource, ownership):
    return encoding.partition(resource, ownership, local_piece_names, PIECE_COUNT, "Mole Prospector")


def stage_variant(model, owner, expected, pieces):
    return encoding.stage_variant(model, owner, expected, pieces, palette="slate-orange", scale=SCALE)


def build(inputs):
    resource, owner, engineering = authenticated(inputs)
    supports = partition(resource, owner)
    encoded, bounds = encoding.encode_hull(
        resource, owner, supports, counts=COUNTS, scale=SCALE, palette="slate-orange",
        magic=MAGIC, visual_magic=VISUAL_MAGIC, length=46,
    )
    manifest = encoding.source_manifest(
        encoded, bounds, hull="SH017", revision=LEGACY_REVISION, design_sha=DESIGN_SHA,
        scale=SCALE, counts=COUNTS, piece_count=len(supports[2]),
        physical_authority={
            "status": engineering["status"],
            "dryMassKg": engineering["dryMassKilograms"],
            "sha256": pin(inputs["physical.json"])["sha256"],
        },
        legacy_inputs={name: {"path": path, **pin(inputs[name])} for name, (path, _) in PINS.items()},
        shared_textures=encoding.textures(resource, ROOT),
    )
    encoded["MANIFEST.json"] = json_bytes(manifest)
    return encoded


def main():
    encoding.run_original_source_cli(
        __doc__, ASSETS, PINS, build, hull="SH017", revision=LEGACY_REVISION,
        manifest_sha=MANIFEST_SHA, piece_count=PIECE_COUNT,
    )


if __name__=="__main__":
    main()
