"""Replay the exact original SH062 clearance and joint proofs."""

import sys

from original_hull_joint_proof import OriginalHullLayout, verify_original_contacts
from prepare_moose_clipper import INTEGRATION, ORIGINAL, encode_json, prepare

LAYOUT = OriginalHullLayout(
    identity="SH062", hull="Moose Clipper", detail_vertices=1790, detail_faces=3468, routes=7, joints=6,
)


def verify():
    return verify_original_contacts(ORIGINAL, INTEGRATION, prepare(), LAYOUT)


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
