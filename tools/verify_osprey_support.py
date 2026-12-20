"""Replay Osprey Support's calibrated original joins and inspection routes."""

import sys

import prepare_osprey_support as source
from hull_candidate_replay import CandidateInventory, section as section, verify_original_routes

OVERLAPS = {(0, 21),
 (0, 22),
 (1, 24),
 (1, 25),
 (2, 20),
 (2, 21),
 (2, 22),
 (3, 12),
 (7, 23),
 (7, 24),
 (7, 25),
 (9, 12),
 (12, 13),
 (12, 16),
 (12, 17),
 (12, 20),
 (12, 23),
 (13, 20),
 (13, 23),
 (16, 20),
 (17, 23),
 (18, 19),
 (20, 21),
 (23, 24),
 (26, 27),
 (28, 29)}


HULL = "Osprey Support"
INVENTORY = CandidateInventory(fixed=8, wells=12, lofts=8)
ROUTES = {"dorsal", "ventral", "port-outboard", "starboard-outboard",
          "between-aft-drives", "inside-port-boom", "inside-starboard-boom"}


def verify():
    return verify_original_routes(source, "SH155", HULL, INVENTORY, OVERLAPS, ROUTES)


if __name__ == "__main__":
    sys.stdout.buffer.write(source.encode_json(verify()))
