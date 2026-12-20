"""Replay Armadillo Miner's calibrated original joins and inspection routes."""

import sys

from prepare_armadillo_miner import INTEGRATION, ORIGINAL, collision_inputs, encode_json, load_source, prepare, require
from hull_candidate_replay import (
    CandidateInventory,
    section as section,
    verify_candidate,
    verify_contacts,
    verify_routes,
)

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
    _, _, _, source_models, bindings = load_source()
    _, _, _, _, names, scaled = collision_inputs()
    streams = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == streams[name], f"changed SH168 proof input: {name}")
    owners = bindings[1:]
    fixed, wells, arcs = verify_candidate(
        ORIGINAL / "GENERATED-COLLISION.json", source_models[1:], owners, INVENTORY, HULL
    )
    scaled_models = [model for model, _ in scaled[1:]]
    contacts = verify_contacts(INTEGRATION, scaled_models, owners, OVERLAPS, HULL)
    clearance = verify_routes(INTEGRATION / "CONTACT-CANDIDATE.json", names, scaled, ROUTES, HULL)
    return {"clearanceMillimetres": clearance, "originalOverlaps": contacts,
            "unchangedNativeParts": fixed, "recessedNativeWells": wells, "retainedArcs": arcs}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
