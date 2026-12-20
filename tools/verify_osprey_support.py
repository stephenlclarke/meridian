"""Replay Osprey Support's calibrated original joins and inspection routes."""

import sys

from prepare_osprey_support import INTEGRATION, ORIGINAL, collision_inputs, encode_json, load_source, prepare, require
from hull_candidate_replay import (
    CandidateInventory,
    section as section,
    verify_candidate,
    verify_contacts,
    verify_routes,
)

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
    _, _, _, source_models, bindings = load_source()
    _, _, _, _, names, scaled = collision_inputs()
    streams = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == streams[name], f"changed SH155 proof input: {name}")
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
