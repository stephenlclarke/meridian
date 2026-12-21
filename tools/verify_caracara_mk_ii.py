"""Replay Caracara Mk II's calibrated original joins and inspection routes."""

import sys

import prepare_caracara_mk_ii as source
from hull_candidate_replay import CandidateInventory, section as section, verify_original_routes

OVERLAPS = {(0, 7),
 (0, 8),
 (0, 9),
 (0, 11),
 (0, 14),
 (1, 14),
 (2, 11),
 (3, 7),
 (4, 8),
 (5, 7),
 (5, 8),
 (6, 7),
 (6, 8),
 (6, 18),
 (6, 20),
 (7, 17),
 (8, 19),
 (9, 10),
 (11, 12),
 (14, 15),
 (17, 18),
 (19, 20)}


HULL = "Caracara Mk II"
INVENTORY = CandidateInventory(fixed=9, wells=4, lofts=6)
ROUTES = {"dorsal", "ventral", "port-outboard", "starboard-outboard",
          "through-collars-under-body", "port-through-collars", "starboard-through-collars"}


def verify():
    return verify_original_routes(source, "SH170", HULL, INVENTORY, OVERLAPS, ROUTES)


if __name__ == "__main__":
    sys.stdout.buffer.write(source.encode_json(verify()))
