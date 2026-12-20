"""Replay Armadillo Miner's calibrated original joins and inspection routes."""

import sys

import prepare_armadillo_miner as source
from hull_candidate_replay import CandidateInventory, section as section, verify_original_routes

OVERLAPS = {(0, 5),
 (0, 6),
 (0, 7),
 (0, 13),
 (0, 15),
 (0, 18),
 (1, 5),
 (2, 5),
 (3, 15),
 (4, 18),
 (6, 13),
 (6, 14),
 (9, 10),
 (11, 12),
 (13, 14),
 (15, 16),
 (18, 19)}


HULL = "Armadillo Miner"
INVENTORY = CandidateInventory(fixed=5, wells=4, lofts=8)
ROUTES = {"dorsal", "ventral", "port-outboard", "starboard-outboard",
          "between-aft-drives", "under-port-hopper-collars", "under-starboard-hopper-collars"}


def verify():
    return verify_original_routes(source, "SH168", HULL, INVENTORY, OVERLAPS, ROUTES)


if __name__ == "__main__":
    sys.stdout.buffer.write(source.encode_json(verify()))
