"""Recheck the original SH032 fit witnesses and complete support bounds on every platform."""
import argparse
import hashlib
import json
import sys

import numpy as np

from hull_fit_replay import certified_piece, certify_surface, exact_original_difference
from measure_panther_explorer_air import ASSETS, load
from prepare_panther_explorer_geometry import DETAIL, NATIVE, SUPPORT_VERTICES, require
from prepare_panther_explorer_studio import OUTPUT
from verify_panther_explorer_geometry import verify as verify_contacts


INTEGRATION = OUTPUT.parent
FAN_SHA256 = '6cada83aa00b416a378f10886393d5e210170dbe30783f5539818b9f2f142e65'
SOURCE_SHA256 = '16ececf28c3263984ce990bd44534bc60821388307226aa08a0bd116577fc4c7'
REPORTS = {'split': ('SURFACE-FIT.json', '58912c92a5317c881dc014160e65be4b58a9a7564a86b1f1e7a1cc77f8674da4'),
           'whole': ('UNSPLIT-FIT.json', 'cfcdd453110367032a672a209ebe841beb4d1a096065677da378406d59c0a71c')}


def geometry(mode):
    require(hashlib.sha256((ASSETS / 'SOURCE-GEOMETRY.json').read_bytes()).hexdigest() == SOURCE_SHA256,
            'Changed Explorer source manifest')
    vertices, names, ids, meshes = load()
    require(np.abs(vertices).max() < 32, 'Coordinate exceeds the fixed grid audit range')
    groups = {}
    for name, group in zip(names, ids, strict=True):
        if mode == 'whole' and '-curved-support-' in name:
            name = name.split('-curved-support-', 1)[0] + '-curved-support'
        groups.setdefault(name, []).extend(group.tolist())
    return vertices, {name: np.asarray(sorted(points)) for name, points in groups.items()}, meshes


def pinned_json(name, digest):
    raw = (INTEGRATION / name).read_bytes()
    require(hashlib.sha256(raw).hexdigest() == digest, f"Changed SH032 certificate input {name}")
    return json.loads(raw)


def certified_pieces(vertices, groups, fans):
    require(list(fans) == list(groups), "Incomplete SH032 support fan registry")
    return {name: certified_piece(vertices, ids, fans[name], f'SH032 fan {name}')
            for name, ids in groups.items()}


def surface_fit(mode):
    vertices, groups, meshes = geometry(mode)
    fans = pinned_json("SUPPORT-FAN.json", FAN_SHA256)[mode]
    pieces = certified_pieces(vertices, groups, fans)
    original = pinned_json(*REPORTS[mode])["summary"]
    return certify_surface(vertices, meshes, pieces, original, 'SH032')


def original_difference():
    vertices, _, meshes = geometry("split")
    split = meshes["native"][0]
    return exact_original_difference(vertices, meshes,
                                     (("detailed", range(split, split + NATIVE[0])), ("native", range(DETAIL[0]))))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--difference", action="store_true")
    modes.add_argument("--unsplit", action="store_true")
    modes.add_argument("--contact", action="store_true")
    args = parser.parse_args()
    if args.contact:
        report = verify_contacts()
    elif args.difference:
        report = original_difference()
    else:
        report = surface_fit("whole" if args.unsplit else "split")
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode("utf-8"))
