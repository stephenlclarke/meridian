"""Authenticate and pack the original Raven with source-owned local supports."""

from collections import Counter
from fractions import Fraction
from pathlib import Path


import original_hull_encoding as encoding
from original_hull_encoding import json_bytes, pin, require

BROKEN_SPAR_RAISED_SHOULDER = "broken spar raised shoulder"

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/fleet/sh015"
LEGACY_REVISION = "a11fe16924d87d06021816f9037952afcbac08db"
PINS = {
    "resource.toml": ("Sources/L337Core/Resources/Ships/SH015.toml", "2a1173b5437c16144bf46b921e8888b229685bc7d046b8fc8e4a14eb1702c412"),
    "contract.toml": ("docs/fleet-design-v2/ships/SH015.toml", "9996fa6457ac946c7f01ed8dcab21275b17f260fd4f4cf106bd9d0fa1df71c66"),
    "native-source.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/SH015.json", "65e64ab37093999801a7267c7054ee3208b9b515a44169f26c46bfb02e419b66"),
    "native-export-manifest.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/manifest.json", "118b05757dc54096faa15dd79801f38999b87fe9424f1b3513133ead94f71971"),
    "physical.json": ("Sources/L337Core/Resources/OriginalFleetPhysical/SH015.json", "1de6745b7b55bdd273ed863e5e714691fc78eb6a449af1a4af2007094d919952"),
    "ownership.json": ("docs/milestones/fleet-physical/creator-ownership-records/SH015.json", "1649cdd7aa44135bc7dce9516da4b9d8112b2c9bf1953ff33806177ad2836846"),
    "LICENSE": ("LICENSE", "033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766"),
}
DESIGN_SHA = "e91491dc97b465dea7c09c06f0d0da96a50b8ab0155d3e2af22ed1f99a14e1ca"
MANIFEST_SHA = "b66cba3e414994f0c11317948ad23b31125a7d27c6fe10cf98395ab1e5f7f8f3"
SCALE = Fraction(30000, 2521)
COUNTS = ((2080, 3496, 166), (544, 976, 28))
PIECE_COUNT = 70
MAGIC = b"MSH015V1"
VISUAL_MAGIC = b"SH015VZ1"


def authenticated(inputs):
    return encoding.authenticate(
        inputs, PINS, hull="SH015", name="Raven",
        design_sha=DESIGN_SHA, scale=SCALE, speed="46.0",
    )


def local_piece_names(parts, variant):
    """Use creator ownership; keep original detailed/candidate wells separate."""
    ordinary = Counter()
    for part in parts:
        name = part["name"]
        if "/service-well-" in name:
            yield f'{variant}: {name.split("/recess-service-strut-",1)[0]}'
        elif name == BROKEN_SPAR_RAISED_SHOULDER:
            # The two identical authored labels occur in negative-X, then positive-X order
            # in both R3-owned source lists; do not merge across the spar.
            side = ("negative X","positive X")[ordinary[name]]
            ordinary[name] += 1
            yield f"{name} ({side})"
        else:
            require(ordinary[name] == 0, f"Unresolved repeated creator name: {name}")
            ordinary[name] += 1
            yield name
    require(ordinary[BROKEN_SPAR_RAISED_SHOULDER] == 2, "Changed original shoulder ownership")


def partition(resource, ownership):
    slots = {}
    tables = []
    for model, variant in (("design","detailed"),("nativeDesign","nativeCandidate")):
        parts = ownership["models"][model]["parts"]
        memberships = {}
        for part, name in zip(parts, local_piece_names(parts,variant), strict=True):
            piece = slots.setdefault(name,len(slots))
            start, count = part["vertexStart"], part["vertexCount"]
            require(all(v not in memberships for v in range(start,start+count)), "Overlapping original component")
            memberships.update((v,piece) for v in range(start,start+count))
            if name.startswith(BROKEN_SPAR_RAISED_SHOULDER):
                xs = [p[0] for p in resource[model]["vertices"][start:start+count]]
                require((max(xs)<0 if "negative" in name else min(xs)>0), "Shoulder side changed")
        tables.append(memberships)
    require(len(slots) == PIECE_COUNT, "Changed Raven local support count")
    return *tables,list(slots)


def stage_variant(model, owner, expected, pieces):
    return encoding.stage_variant(model, owner, expected, pieces, palette="rust-ivory", scale=SCALE)


def build(inputs):
    resource, owner, engineering = authenticated(inputs)
    supports = partition(resource, owner)
    encoded, bounds = encoding.encode_hull(
        resource, owner, supports, counts=COUNTS, scale=SCALE, palette="rust-ivory",
        magic=MAGIC, visual_magic=VISUAL_MAGIC, length=30,
    )
    manifest = encoding.source_manifest(
        encoded, bounds, hull="SH015", revision=LEGACY_REVISION, design_sha=DESIGN_SHA,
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
        __doc__, ASSETS, PINS, build, hull="SH015", revision=LEGACY_REVISION,
        manifest_sha=MANIFEST_SHA, piece_count=PIECE_COUNT,
    )


if __name__=="__main__":
    main()
