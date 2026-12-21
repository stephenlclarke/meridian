"""Replay the exact original SH064 clearance and joint proofs."""

from fractions import Fraction
import json
import sys

from prepare_arna_cutter import INTEGRATION, ORIGINAL, encode_json, prepare, require
from original_hull_joint_proof import (
    OriginalHullLayout, load_original_contact_geometry, verify_clearances, verify_joints,
)


def deck_contact_faces(source, span, point, groups):
    vertices, faces, membership = source
    offset, end = span
    x, y, z = point
    found = {}
    for face_index in range(offset, end):
        face = faces[face_index]
        slot = membership[face[0]]
        if slot not in groups or not all(membership[index] == slot and vertices[index][1] == y for index in face):
            continue
        triangle = [vertices[i] for i in face]
        pa, pb, pc = triangle
        normal_y = (pb[2] - pa[2]) * (pc[0] - pa[0]) - (pb[0] - pa[0]) * (pc[2] - pa[2])
        # Each oriented edge must place the witness strictly inside the x-z face projection.
        edge_pairs = ((pa, pb), (pb, pc), (pc, pa))
        if not all(((q[2] - p[2]) * (x - p[0]) - (q[0] - p[0]) * (z - p[2])) * normal_y > 0
                   for p, q in edge_pairs):
            continue
        require(normal_y * groups[slot] > 0 and slot not in found, "wrong Arna Cutter deck face orientation")
        found[slot] = face_index - offset
    require(set(found) == set(groups), "missing Arna Cutter flush deck contact")
    return found


def prove_deck_contacts(vertices, faces, membership, group_names, detail_faces):
    """Find each unchanged, oppositely oriented deck contact in both mesh levels."""
    y = Fraction(-7, 2)
    x = Fraction(37, 100)
    fixtures = {"aft-compartment": Fraction(-152, 10), "centre-compartment": Fraction(6, 10),
                "forward-compartment": Fraction(149, 10)}
    result = {}
    for compartment, z in fixtures.items():
        groups = {group_names.index("keel-deck"): 1, group_names.index(compartment): -1}
        views = {}
        for lod, offset, end in (("detailed", 0, detail_faces), ("native", detail_faces, len(faces))):
            found = deck_contact_faces((vertices, faces, membership), (offset, end), (x, y, z), groups)
            views[lod] = {group_names[slot]: found[slot] for slot in groups}
        result[compartment] = {"pointMetres": [float(x), float(y), float(z)], "sourceFaces": views}
    return result


LAYOUT = OriginalHullLayout("SH064", "Arna Cutter", 1628, 3132, 7, 5)


def verify():
    geometry = load_original_contact_geometry(ORIGINAL, prepare(), LAYOUT)
    faces, vertices, membership, names = geometry
    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = verify_clearances(routes, names, vertices, membership, LAYOUT)
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_joints(bindings, geometry, LAYOUT)
    contacts = prove_deck_contacts(vertices, faces, membership, names, LAYOUT.detail_faces)
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked, "flushDeckContacts": contacts}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
