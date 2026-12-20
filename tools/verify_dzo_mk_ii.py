"""Replay the exact original SH075 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_dzo_mk_ii import INTEGRATION, ORIGINAL, encode_json, prepare, require
from dzo_collar_support import collar_cloud, original_joint_names, swept_triangle
from verify_eagle_cruiser_geometry import inside_y, separating_planes


def occupied_collar_centres(names, vertices, faces, membership, detail_faces):
    centers = {}
    for side, x in (("port", -7.865), ("starboard", 7.865)):
        slot = names.index(f"{side}-float")
        for end, z in (("aft", -14.549), ("forward", 13.451)):
            point = (x, -.96, z)
            result = centers[f"{side}-{end}"] = {"pointMetres": list(point)}
            for lod, part_faces in (("detailed", faces[:detail_faces]), ("native", faces[detail_faces:])):
                triangles = [[vertices[i] for i in face] for face in part_faces if all(membership[i] == slot for i in face)]
                require(len(triangles) == (384 if lod == "detailed" else 32), "wrong Dzo Mk II float surface")
                result[lod] = list(inside_y(tuple(map(Fraction, point)), triangles))
    return centers


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin", "collision-piece-membership.bin", "COLLISION-PIECES.json"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH075 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 4862, 9612
    vertices = [tuple(map(Fraction, item)) for item in struct.iter_unpack("<3d", derived["source.vertices"][16:])]
    membership = derived["source-piece-membership.bin"]
    pieces = [[] for _ in names]
    for slot, vertex in zip(membership, vertices, strict=True):
        pieces[slot].append(vertex)

    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = {}
    for route in routes:
        sweep = swept_triangle(route)
        distance = separating_planes(pieces, sweep, route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Dzo Mk II sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Dzo Mk II route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = original_joint_names(
        bindings, names, vertices, faces, membership, (detail_vertices, detail_faces), "Dzo Mk II",
    )
    require(len(set(checked)) == len(checked) == 6, "wrong Dzo Mk II original joint count")
    centers = occupied_collar_centres(names, vertices, faces, membership, detail_faces)
    collisions = collar_cloud(derived, vertices, faces, 56, 512, "Dzo Mk II")
    refinements = {}
    split_routes = json.loads((INTEGRATION / "SPLIT-ROUTES.json").read_bytes())
    for route, split in zip(routes, split_routes, strict=True):
        require((route["name"], route["triangle"], route["travel"]) == (split["name"], split["triangle"], split["travel"]),
                "changed Dzo Mk II split inspection sweep")
        sweep = swept_triangle(split)
        guard = separating_planes(collisions, sweep, split["axes"])
        require(guard == split["clearanceMillimetres"] and guard >= clearances[split["name"]],
                "changed Dzo Mk II local collar span clearance")
        refinements[split["name"]] = guard
    return {"clearanceMillimetres": clearances, "collisionClearanceMillimetres": refinements, "sourceJointNames": checked, "occupiedCollarCentres": centers}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
