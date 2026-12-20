"""Replay original split-arc topology, guarded routes and source overlaps."""

from collections import Counter
from dataclasses import dataclass
from fractions import Fraction
import json

from dzo_collar_support import swept_triangle
from hull_contact_geometry import require
from verify_eagle_cruiser_geometry import inside_y, separating_planes


@dataclass(frozen=True)
class OriginalArcLayout:
    identity: str
    hull: str
    ring_sampling: tuple[tuple[int, int], ...]
    bow_gap_z: float
    aperture_x: float
    overlaps: frozenset[tuple[int, int]]


def arc_topology(model, ring, major, minor, hull):
    first = ring["faceStart"]
    count = ring["faceCount"]
    faces = model["faces"][first:first+count]
    edges = Counter((a,b) for face in faces for a,b in zip(face,face[1:]+face[:1],strict=True))
    require(all(n == edges[(b,a)] == 1 for (a,b),n in edges.items()), f"{hull} arc lost closure or winding")
    used = {vertex for face in faces for vertex in face}
    require(len(used) == ring["vertexCount"], f"{hull} arc lost source vertices")
    euler = len(used) - len(edges)//2 + len(faces)
    require(euler == 2, f"{hull} open arc changed topology")
    rings = [(min(face)//minor,max(face)//minor) for face in faces]
    require(all(b in (a,a+1) for a,b in rings), "open arc gained a wrap face")
    end_shapes = [a for a,b in rings if a == b]
    require(Counter(end_shapes) == {0:minor-2,major-1:minor-2}, "open arc lost an original end cap")
    return euler


def verify_routes(integration, names, scaled, hull):
    pieces = [[] for _ in names]
    for model, membership in scaled:
        for vertex, slots in zip(model["vertices"], membership, strict=True):
            for slot in slots:
                pieces[slot].append(tuple(map(Fraction, vertex)))

    route_path = integration / "CONTACT-CANDIDATE.json"
    guarded = {}
    for route in json.loads(route_path.read_bytes()):
        swept = swept_triangle(route)
        distance = separating_planes(pieces,swept,route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100, f"changed {hull} route clearance")
        guarded[route["name"]] = distance
    require(set(guarded) == {"bow-gap", *(f"{side}-aperture-{z:+}" for side in ("port","starboard") for z in (-4,0,4))},
            f"missing {hull} aperture routes")
    return guarded


def verify_overlaps(recorded, scaled, part_sets, expected, hull):
    require(not recorded["lost"] and not recorded["unresolved"], f"unresolved original {hull} join")
    original, candidate = [row[0] for row in scaled[1:]]
    contacts = set()
    for bond in recorded["retained"]:
        a, b = bond["parts"]
        verified = []
        for model,parts,key in ((original,part_sets[1],"archiveOverlap"),
                                (candidate,part_sets[2],"candidateOverlap")):
            require([parts[i]["name"] for i in (a,b)] == bond["names"], f"changed {hull} joint identity")
            witness = bond[key]
            point = tuple(map(Fraction,witness["pointMetres"]))
            parity = []
            for part in (parts[a],parts[b]):
                first = part["faceStart"]
                end = first + part["faceCount"]
                faces = [[tuple(map(Fraction,model["vertices"][i])) for i in row]
                         for row in model["faces"][first:end]]
                parity.append(list(inside_y(point,faces)))
            verified.append(parity == witness["hitCountsAboveBelow"])
        require(all(verified), f"changed {hull} original overlap")
        contacts.add((a,b))
    require(contacts == expected, f"missing {hull} original overlap witness")
    return contacts


def verify_apertures(recorded, scaled, part_sets, layout):
    topology, aperture = {}, {}
    for lod,(model,_),parts,(major,minor) in zip(
        ("detailed","archivedNative","candidateNative"),scaled,part_sets,layout.ring_sampling,strict=True
    ):
        topology[lod] = arc_topology(model, parts[0], major, minor, layout.hull)
        ring = model["vertices"][:major*minor]
        clouds = [ring[i*minor:(i+2)*minor] for i in range(major-1)]
        for piece in parts[1:]:
            first = piece["vertexStart"]
            clouds.append(model["vertices"][first:first+piece["vertexCount"]])
        clouds = [[tuple(map(Fraction,p)) for p in cloud] for cloud in clouds]
        aperture[lod] = {}
        probes = [("bow-gap",0,layout.bow_gap_z)] + [
            (f"{side}-aperture-{z:+}",sign*layout.aperture_x,z)
            for side,sign in (("port",-1),("starboard",1)) for z in (-4,0,4)
        ]
        for route,x,z in probes:
            proof = recorded[lod][route]
            tri = [[x-.035,-5,z],[x+.035,-5,z],[x,-5,z+.07]]
            swept = [tuple(map(Fraction,p)) for p in tri + [[a,9,c] for a,_,c in tri]]
            mm = separating_planes(clouds,swept,proof["axes"])
            require(mm == proof["clearanceMillimetres"] and mm > 100, "changed independent aperture proof")
            aperture[lod][route] = mm
    return topology, aperture


def verify_arc_source(original, integration, derived, names, scaled, part_sets, layout):
    for name in ("source.vertices", "source-triangles.bin", "collision-piece-membership.bin"):
        require((original / name).read_bytes() == derived[name], f"changed {layout.identity} proof input: {name}")
    guarded = verify_routes(integration, names, scaled, layout.hull)
    contact = json.loads((integration / "CANDIDATE-CONTACTS-AND-APERTURE.json").read_bytes())
    contacts = verify_overlaps(contact["contacts"], scaled, part_sets, layout.overlaps, layout.hull)
    topology, aperture = verify_apertures(contact["aperture"], scaled, part_sets, layout)
    return {"clearanceMillimetres": guarded, "originalOverlaps": sorted(contacts),
            "openArcEulerCharacteristic": topology, "independentApertureMillimetres": aperture}
