"""Replay the exact original SH080 clearance and joint proofs."""

from dataclasses import replace
import json
import sys

from carabao_joint_proof import interbay_spacing, prove_rail_contacts
from original_hull_joint_proof import (
    OriginalHullLayout, load_original_contact_geometry, verify_clearances, verify_joints,
)
from prepare_carabao_highliner import INTEGRATION, ORIGINAL, encode_json, prepare, require


LAYOUT = OriginalHullLayout("SH080", "Carabao Highliner", 1506, 2856, 7, 14)


def verify():
    geometry = load_original_contact_geometry(ORIGINAL, prepare(), LAYOUT)
    faces, vertices, membership, names = geometry
    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = verify_clearances(routes, names, vertices, membership, LAYOUT)
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_joints(bindings, *geometry, LAYOUT)
    require("passenger-spine-to-cabin" in checked, "missing original shared Highliner joints")
    rail_source = json.loads((INTEGRATION / "DETAILED-SPINE-JOINTS.json").read_bytes())
    spine_contacts = verify_joints(rail_source, *geometry, replace(LAYOUT, joints=2),
                                   source_lods=frozenset(("detailed",)))
    require(set(spine_contacts) == {"port-spine-rail", "starboard-spine-rail"}, "missing original Highliner rail joints")
    rail_slots = {names.index(name) for name in spine_contacts}
    require(not rail_slots.intersection(membership[LAYOUT.detail_vertices:]), "Highliner native mesh gained a detail rail")
    spacing = interbay_spacing(vertices, membership, names, LAYOUT.hull)
    rails = prove_rail_contacts(vertices, faces, membership, names, LAYOUT)
    return {
        "clearanceMillimetres": clearances,
        "sourceJointNames": checked,
        "detailedSpineRailJoints": spine_contacts,
        "detailedFlushRailContacts": rails,
        "originalInterbaySpacingMillimetres": spacing,
    }


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
