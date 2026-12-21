"""Replay the exact original SH059 clearance and joint proofs."""

import sys

from original_hull_joint_proof import OriginalHullLayout, verify_original_contacts
from prepare_barbary import INTEGRATION, ORIGINAL, encode_json, prepare

LAYOUT = OriginalHullLayout(
    identity="SH059", hull="Barbary", detail_vertices=1976, detail_faces=3852, routes=7, joints=8,
)


def verify():
    return verify_original_contacts(ORIGINAL, INTEGRATION, prepare(), LAYOUT)


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
