"""Replay the exact original SH081 clearance and joint proofs."""

from fractions import Fraction
import json
import struct
import sys

from prepare_jaguar import INTEGRATION, ORIGINAL, encode_json, prepare, require
from hull_joint_replay import verify_mesh_joints
from verify_eagle_cruiser_geometry import separating_planes


def nozzle_cap_faces(vertices, faces, membership, span, point, directions):
    start, end = span
    x, y, z = point
    found = {}
    for index in range(start, end):
        face = faces[index]
        slot = membership[face[0]]
        if slot not in directions or not all(membership[i] == slot and vertices[i][2] == z for i in face):
            continue
        a, b, c = [vertices[i] for i in face]
        outward = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        if not all(((q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])) * outward > 0
                   for p, q in ((a, b), (b, c), (c, a))):
            continue
        require(outward * directions[slot] > 0 and slot not in found, "wrong Jaguar nozzle cap orientation")
        found[slot] = index - start
    require(set(found) == set(directions), "missing original Jaguar nozzle cap contact")
    return found


def prove_nozzle_contacts(vertices, faces, membership, names, detail_faces):
    z = Fraction(-42)
    result = {}
    for side, cx in (("port", -20), ("starboard", 20)):
        for level, cy in (("lower", -8), ("upper", 8)):
            stem = f"{side}-{level}"
            x = cx + Fraction(1, 5)
            y = cy + Fraction(7, 100)
            directions = {names.index(f"{stem}-pod"): -1, names.index(f"{stem}-nozzle"): 1}
            original_faces = {}
            for lod, start, end in (("detailed", 0, detail_faces), ("native", detail_faces, len(faces))):
                found = nozzle_cap_faces(vertices, faces, membership, (start, end), (x, y, z), directions)
                original_faces[lod] = {names[slot]: index for slot, index in found.items()}
            result[stem] = {"pointMetres": [float(x), float(y), float(z)], "originalFaces": original_faces}
    return result


def prove_joints(bindings, expected_lods, vertices, faces, membership, names, detail_vertices, detail_faces):
    checked = verify_mesh_joints(bindings, (vertices, faces, membership, names),
                                 (detail_vertices, detail_faces), require, "Jaguar", expected_lods)
    require(len(set(checked)) == len(checked), "duplicate Jaguar original joint")
    return checked


def verify():
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == derived[name], f"changed SH081 proof input: {name}")

    names = json.loads(derived["PIECES.json"])["pieces"]
    detail_vertices, detail_faces = 2994, 5820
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
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Jaguar sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == 7, "wrong Jaguar route count")

    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    geometry = (vertices, faces, membership, names, detail_vertices, detail_faces)
    shared_source = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    shared = prove_joints(shared_source, {"detailed", "native"}, *geometry)
    expected = {"deckhouse-to-central-hull", "canopy-to-deckhouse"}
    for side in ("port", "starboard"):
        for level in ("lower", "upper"):
            expected.update((f"{side}-{level}-arm-to-hull", f"{side}-{level}-pod-to-arm"))
        expected.update((f"{side}-forward-connector-to-hull", f"{side}-forward-connector-to-outrigger"))
    require(set(shared) == expected, "changed original Jaguar structural overlaps")
    ridge_source = json.loads((INTEGRATION / "DETAILED-CANOPY-JOINTS.json").read_bytes())
    ridge = prove_joints(ridge_source, {"detailed"}, *geometry)
    require(ridge == ["canopy-ridge-to-canopy"] and names.index("canopy-ridge") not in membership[detail_vertices:],
            "changed original Jaguar canopy ridge")
    contacts = prove_nozzle_contacts(vertices, faces, membership, names, detail_faces)
    return {"clearanceMillimetres": clearances, "sourceJointNames": shared, "detailedCanopyJoints": ridge,
            "flushNozzleContacts": contacts}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
