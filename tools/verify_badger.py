"""Replay the exact original SH068 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_badger import INTEGRATION, ORIGINAL, encode_json, prepare, require
from hull_joint_replay import verify_mesh_joints
from verify_eagle_cruiser_geometry import inside_y, separating_planes


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH068 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 3012, 5912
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
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Badger sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Badger route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_mesh_joints(bindings, (vertices, faces, membership, names),
                                 (detail_vertices, detail_faces), require, "Badger")
    require(len(set(checked)) == len(checked) == 4, "wrong Badger original joint count")
    centers = {}
    for side, x in (("port", -6.025), ("starboard", 6.025)):
        slot = names.index(f"{side}-forward-pod")
        point = (x, -1.96, 14.011)
        centers[side] = {"pointMetres": list(point)}
        for lod, part_faces in (("detailed", faces[:detail_faces]), ("native", faces[detail_faces:])):
            triangles = [[vertices[i] for i in face] for face in part_faces if all(membership[i] == slot for i in face)]
            require(len(triangles) == (256 if lod == "detailed" else 24), "wrong Badger forward pod surface")
            centers[side][lod] = list(inside_y(tuple(map(Fraction, point)), triangles))
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked, "occupiedCollarCentres": centers}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
