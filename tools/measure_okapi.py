"""Recheck the original SH029 fit witnesses and complete support bounds on every platform."""
import argparse
import hashlib
import json
import sys

import numpy as np

from hull_fit_replay import certified_piece, certify_surface, exact_original_difference
from measure_okapi_air import ASSETS, load
from prepare_okapi_geometry import require
from verify_okapi_geometry import INTEGRATION, verify as verify_contacts


FAN_SHA256 = "94f50c3720206841494b85e6f069b77eea427913c70961e008d74c1221902fea"
AUTHOR_FIT_SHA256 = "8696572f135dc9ae7bbe6649f99bb0a3434e6500f3d087638d0d8cf80f3f0c8b"


def source():
    manifest = (ASSETS / 'SOURCE-GEOMETRY.json').read_bytes()
    require(hashlib.sha256(manifest).hexdigest() == 'b68a0357f478afa9e89a57d59bc2bf9f835f1c4f1bd565b9eef0791c5aceda31', 'Changed Okapi source manifest')
    vertices, names, groups, meshes = load()
    require(np.abs(vertices).max() < 32, 'Coordinates exceed the certified grid range')
    return vertices, names, groups, meshes


def pinned_json(name, digest):
    raw = (INTEGRATION / name).read_bytes()
    require(hashlib.sha256(raw).hexdigest() == digest, f"Changed SH029 certificate input {name}")
    return json.loads(raw)


def certified_pieces(vertices, names, groups, fans):
    require(list(fans) == list(names), "Incomplete SH029 support fan registry")
    return {name: certified_piece(vertices, ids, fans[name], f"SH029 fan {name}")
            for name, ids in zip(names, groups, strict=True)}


def surface_fit():
    vertices, names, groups, meshes = source()
    fans = pinned_json("SUPPORT-FAN.json", FAN_SHA256)
    pieces = certified_pieces(vertices, names, groups, fans)
    original = pinned_json("SURFACE-FIT.json", AUTHOR_FIT_SHA256)["summary"]
    return certify_surface(vertices, meshes, pieces, original, 'SH029')


def original_difference():
    vertices, _, _, meshes = source()
    split = meshes['native'][0]
    return exact_original_difference(vertices, meshes, (('detailed', range(split, len(vertices))),
                                                      ('native', range(split))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--difference", action="store_true")
    mode.add_argument("--contact", action="store_true")
    args = parser.parse_args()
    if args.contact:
        report = verify_contacts()
    elif args.difference:
        report = original_difference()
    else:
        report = surface_fit()
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode("utf-8"))
