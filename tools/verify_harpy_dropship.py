"""Replay the exact original SH046 clearance and joint proofs."""

import sys

from original_hull_joint_proof import OriginalHullLayout, verify_original_contacts
from prepare_harpy_dropship import INTEGRATION, ORIGINAL, encode_json, prepare

LAYOUT = OriginalHullLayout(
    identity="SH046", hull="Harpy Dropship", detail_vertices=1628, detail_faces=3132, routes=7, joints=7,
)


def verify():
    return verify_original_contacts(ORIGINAL, INTEGRATION, prepare(), LAYOUT)


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
