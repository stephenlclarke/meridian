"""Replay the exact original SH077 clearance and joint proofs."""

from fractions import Fraction
import json
import sys

from prepare_tamaraw import INTEGRATION, ORIGINAL, encode_json, prepare, require
from original_hull_joint_proof import (
    OriginalHullLayout, load_original_contact_geometry, verify_clearances, verify_joints,
)


def prove_rail_contacts(vertices, faces, membership, names, detail_faces):
    y, z = Fraction(79, 100), Fraction(37, 100)
    result = {}
    for side, sign in (("port", -1), ("starboard", 1)):
        x = sign * Fraction(27, 2)
        rail = names.index(f"{side}-rail")
        hull = names.index("central-hull")
        directions = {hull: sign, rail: -sign}
        found = {}
        require(all(membership[corner] != rail for face in faces[detail_faces:] for corner in face),
                "Tamaraw rail appeared in the original native mesh")
        for index, face in enumerate(faces[:detail_faces]):
            slot = membership[face[0]]
            if slot not in directions or not all(membership[i] == slot and vertices[i][0] == x for i in face):
                continue
            a, b, c = [vertices[i] for i in face]
            outward = (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1])
            if not all(((q[1] - p[1]) * (z - p[2]) - (q[2] - p[2]) * (y - p[1])) * outward > 0
                       for p, q in ((a, b), (b, c), (c, a))):
                continue
            require(outward * directions[slot] > 0 and slot not in found, "wrong Tamaraw flush face orientation")
            found[slot] = index
        require(set(found) == set(directions), "missing Tamaraw flush side-rail contact")
        result[side] = {"pointMetres": [float(x), float(y), float(z)],
                        "detailedFaces": {names[slot]: index for slot, index in found.items()}}
    return result


LAYOUT = OriginalHullLayout("SH077", "Tamaraw", 1992, 3864, 7, 8)


def verify():
    geometry = load_original_contact_geometry(ORIGINAL, prepare(), LAYOUT)
    faces, vertices, membership, names = geometry
    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = verify_clearances(routes, names, vertices, membership, LAYOUT)
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_joints(bindings, *geometry, LAYOUT)
    contacts = prove_rail_contacts(vertices, faces, membership, names, LAYOUT.detail_faces)
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked, "detailedFlushRailContacts": contacts}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
