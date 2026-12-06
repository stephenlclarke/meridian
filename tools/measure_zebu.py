"""Recheck the original SH036 fit witnesses and complete support bounds on every platform."""
import argparse
import hashlib
import json
import sys

from hull_fit_replay import certified_piece, certify_surface, exact_original_difference
from measure_zebu_surface_fit import load
from prepare_zebu_studio import INTEGRATION, NAMES, require


FAN_SHA256 = "cdea3bf34967ae6f694b59d6f38cbc63288eda0bb5b5c9dbca8aa74052676b29"
AUTHOR_FIT_SHA256 = "380fed42a6851afbc710abf8385f71b677c7e67cd853f0899b3a46065481990d"


def pinned_json(name, digest):
    raw = (INTEGRATION / name).read_bytes()
    require(hashlib.sha256(raw).hexdigest() == digest, f"Changed SH036 certificate input {name}")
    return json.loads(raw)


def certified_pieces(vertices, groups, fans):
    require(list(fans) == list(NAMES), "Incomplete SH036 support fan registry")
    return {name: certified_piece(vertices, ids, fans[name], f'SH036 fan {name}')
            for name, ids in zip(NAMES, groups, strict=True)}


def surface_fit():
    vertices, _, groups, meshes = load()
    fans = pinned_json("SUPPORT-FAN.json", FAN_SHA256)
    pieces = certified_pieces(vertices, groups, fans)
    original = pinned_json("SURFACE-FIT.json", AUTHOR_FIT_SHA256)["summary"]
    return certify_surface(vertices, meshes, pieces, original, 'SH036')


def original_difference():
    vertices, _, _, meshes = load()
    split = meshes["native"][0]
    return exact_original_difference(vertices, meshes,
                                     (("detailed", range(split, len(vertices))), ("native", range(split))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--difference", action="store_true")
    args = parser.parse_args()
    report = original_difference() if args.difference else surface_fit()
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode("utf-8"))
