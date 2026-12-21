"""Replay the exact original SH070 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_baza_mk_ii import INTEGRATION, ORIGINAL, encode_json, prepare, require
from hull_joint_replay import verify_mesh_joints
from verify_eagle_cruiser_geometry import separating_planes


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH070 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 1240, 2364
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
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Baza Mk II sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Baza Mk II route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_mesh_joints(bindings, (vertices, faces, membership, names),
                                 (detail_vertices, detail_faces), require, "Baza Mk II")
    require(len(set(checked)) == len(checked) == 7, "wrong Baza Mk II original joint count")
    strip_gaps = {}
    for side in ("port", "starboard"):
        wing = pieces[names.index(f"{side}-wing")]
        strip = pieces[names.index(f"{side}-upper-strip")]
        wing_top = max(point[1] for point in wing)
        strip_bottom = min(point[1] for point in strip)
        require(strip_bottom - wing_top > Fraction(149, 1000), "Baza Mk II wing gap closed")
        source_gap = Fraction(str(float(strip_bottom))) - Fraction(str(float(wing_top)))
        require(source_gap == Fraction(3, 20), "Baza Mk II original wing gap changed")
        strip_gaps[side] = 150
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked,
            "originalWingToUpperStripGapMillimetres": strip_gaps}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
