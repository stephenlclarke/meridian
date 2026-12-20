"""Replay Caracara Mk II's calibrated original joins and inspection routes."""

import sys

from prepare_caracara_mk_ii import INTEGRATION, ORIGINAL, collision_inputs, encode_json, load_source, prepare, require
from hull_candidate_replay import (
    CandidateInventory,
    section as section,
    verify_candidate,
    verify_contacts,
    verify_routes,
)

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
    _, _, _, source_models, bindings = load_source()
    _, _, _, _, names, scaled = collision_inputs()
    streams = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL / name).read_bytes() == streams[name], f"changed SH170 proof input: {name}")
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
