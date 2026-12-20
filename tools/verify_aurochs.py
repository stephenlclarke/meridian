"""Replay the exact SH092 source contacts and guarded clearance evidence."""
from fractions import Fraction
import json
import sys

from prepare_aurochs import INTEGRATION, ORIGINAL, collision_inputs, encode_json, load_source, prepare, require
from hull_joint_replay import verify_overlap_joints
from verify_eagle_cruiser_geometry import separating_planes


def verify():
    _, _, _, _, names, scaled = collision_inputs()
    _, _, _, _, part_sets = load_source()
    derived = prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((ORIGINAL/name).read_bytes() == derived[name], f"changed SH092 proof input: {name}")

    pieces = [[] for _ in names]
    for model, membership in scaled:
        for vertex, slots in zip(model["vertices"], membership, strict=True):
            for slot in slots:
                pieces[slot].append(tuple(map(Fraction, vertex)))

    route_path = INTEGRATION/"CONTACT-CANDIDATE.json"
    guarded = {}
    for route in json.loads(route_path.read_bytes()):
        hull = [tuple(map(Fraction,p)) for p in route["triangle"]]
        travel = tuple(map(Fraction,route["travel"]))
        swept = hull + [tuple(a-b for a,b in zip(p,travel,strict=True)) for p in hull]
        distance = separating_planes(pieces,swept,route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100, "changed Aurochs route clearance")
        guarded[route["name"]] = distance
    require(set(guarded) == {"dorsal", "ventral", "upper-aft-approach",
                            *(f"{side}-{route}" for side in ("port","starboard")
                              for route in ("outboard","forward-between-capsule-heights"))},
            "missing Aurochs inspection routes")

    contact = json.loads((INTEGRATION/"CANDIDATE-CONTACTS-AND-CLEARANCE.json").read_bytes())
    require(not contact["contacts"]["lost"] and not contact["contacts"]["unresolved"], "unresolved original Aurochs join")
    original, candidate = [row[0] for row in scaled[1:]]
    contacts = verify_overlap_joints(contact["contacts"]["retained"], original, candidate,
                                     part_sets, "archivedOverlap", require, "Aurochs")
    require(contacts == {(0,12),(0,13),(0,14),(0,15),(0,16),(0,17),(1,16),(2,13),(5,10),(10,11),(12,13),(15,16)},
            "missing Aurochs original overlap witness")
    require(set(contact["routeClearanceMillimetres"]) == {"detailed","archivedNative","candidateNative"},
            "missing Aurochs independent route evidence")
    for routes in contact["routeClearanceMillimetres"].values():
        require(set(routes) == set(guarded) and all(isinstance(m,int) and m >= guarded[name] for name,m in routes.items()),
                "changed Aurochs independent clearance")
    def capsule_levels(model, parts):
        levels = []
        for index in (0, 5):
            part = parts[index]
            first = part["vertexStart"]
            end = first + part["vertexCount"]
            levels.append([Fraction(point[1]) for point in model["vertices"][first:end]])
        return min(levels[1]) - max(levels[0])

    gaps = [capsule_levels(model, parts)
            for model, parts in zip((original, candidate), part_sets[1:], strict=True)]
    floor_mm = contact["nativeCargoCapsuleVerticalSeparationMillimetres"]
    require(floor_mm == int(gaps[0] * 1000) and floor_mm == 284
            and gaps[1] * 1000 >= floor_mm, "changed Aurochs cargo capsule separation")
    return {"clearanceMillimetres": guarded, "originalOverlaps": sorted(contacts),
            "nativeCargoCapsuleVerticalSeparationMillimetres": floor_mm}


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
