"""Replay the exact original SH067 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_rhinoceros_trader import INTEGRATION, ORIGINAL, encode_json, prepare, require
from hull_joint_replay import verify_mesh_joints
from verify_eagle_cruiser_geometry import separating_planes


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH067 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 376, 700
    vertices = [tuple(map(Fraction, item)) for item in struct.iter_unpack("<3d", derived["source.vertices"][16:])]
    membership = derived["source-piece-membership.bin"]
    pieces = [[] for _ in names]
    for slot, vertex in zip(membership, vertices, strict=True):
        pieces[slot].append(vertex)

    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = {}
    for route in routes:
        triangle = [tuple(map(Fraction, p)) for p in route["triangle"]]
        travel = tuple(map(Fraction, route["travel"]))
        sweep = triangle + [tuple(a - b for a, b in zip(p, travel, strict=True)) for p in triangle]
        distance = separating_planes(pieces, sweep, route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Rhinoceros Trader sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Rhinoceros Trader route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_mesh_joints(bindings, (vertices, faces, membership, names),
                                 (detail_vertices, detail_faces), require, "Rhinoceros Trader")
    require(len(set(checked)) == len(checked) == 7, "wrong Rhinoceros Trader original joint count")
    deck = names.index("low freight deck[1]")
    gaps = {}
    for label, step, reference, following in (
        ("port-rail-above-deck", 1, deck, names.index("longitudinal low deck support[1]")),
        ("center-rail-above-deck", 1, deck, names.index("longitudinal low deck support[2]")),
        ("starboard-rail-above-deck", 1, deck, names.index("longitudinal low deck support[3]")),
        ("port-casing-ahead-of-luminous-recess", 2,
         names.index("engine_pair/negative side/propulsion luminous recess[1]"),
         names.index("engine_pair/negative side/propulsion casing[1]")),
        ("starboard-casing-ahead-of-luminous-recess", 2,
         names.index("engine_pair/positive side/propulsion luminous recess[1]"),
         names.index("engine_pair/positive side/propulsion casing[1]")),
    ):
        gap = min(point[step] for point in pieces[following]) - max(point[step] for point in pieces[reference])
        require(gap > 0, f"closed Rhino source gap: {label}")
        gaps[label] = gap * 1000 // 1
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked,
            "sourceAxisGapLowerMillimetres": gaps}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
