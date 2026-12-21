"""Replay the exact original SH076 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_hog import INTEGRATION, ORIGINAL, encode_json, prepare, require
from hull_joint_replay import verify_mesh_joints
from verify_eagle_cruiser_geometry import separating_planes


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH076 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 484, 868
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
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Hog sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Hog route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_mesh_joints(bindings, (vertices, faces, membership, names),
                                 (detail_vertices, detail_faces), require, "Hog")
    require(len(set(checked)) == len(checked) == 9, "wrong Hog original joint count")
    gaps = {}
    for label, axis, before, after in (
        ("lower-interdeck-service-well", 1, "lower-service-well", "middle-platform"),
        ("upper-interdeck-service-well", 1, "middle-service-well", "upper-platform"),
    ) + tuple((f"{side}-engine-casing-to-recess", 2, f"{side}-engine-recess", f"{side}-engine-casing")
              for side in ("port", "starboard")) + (
        ("port-stack-brace-to-platform", 0, "port-stack-brace", "lower-platform"),
        ("starboard-platform-to-stack-brace", 0, "lower-platform", "starboard-stack-brace"),
    ):
        first, second = (pieces[names.index(name)] for name in (before, after))
        gap = min(point[axis] for point in second) - max(point[axis] for point in first)
        require(gap > 0, f"closed Hog source gap: {label}")
        gaps[label] = gap * 1000 // 1
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked,
            "sourceAxisGapLowerMillimetres": gaps}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
