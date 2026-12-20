"""Replay the exact original SH079 clearance and joint proofs."""

import json
import sys

from carabao_joint_proof import interbay_spacing, prove_rail_contacts
from original_hull_joint_proof import (
    OriginalHullLayout, load_original_contact_geometry, verify_clearances, verify_joints,
)
from prepare_carabao_freighter import INTEGRATION, ORIGINAL, encode_json, prepare


LAYOUT = OriginalHullLayout("SH079", "Carabao Freighter", 1296, 2448, 7, 13)


def verify():
    geometry = load_original_contact_geometry(ORIGINAL, prepare(), LAYOUT)
    faces, vertices, membership, names = geometry
    routes = json.loads((INTEGRATION / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = verify_clearances(routes, names, vertices, membership, LAYOUT)
    bindings = json.loads((INTEGRATION / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_joints(bindings, *geometry, LAYOUT)
    spacing = interbay_spacing(vertices, membership, names, LAYOUT.hull)
    rails = prove_rail_contacts(vertices, faces, membership, names, LAYOUT)
    return {
        "clearanceMillimetres": clearances,
        "sourceJointNames": checked,
        "detailedFlushRailContacts": rails,
        "originalInterbaySpacingMillimetres": spacing,
    }


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
