"""Replay shared candidate topology, cockpit routes, and component contacts."""

from collections import Counter
from dataclasses import dataclass
from fractions import Fraction
import json

from hull_contact_geometry import require, separating_planes
from verify_eagle_cruiser_geometry import inside_y


@dataclass(frozen=True)
class CandidateInventory:
    fixed: int
    wells: int
    lofts: int


def verify_routes(path, names, scaled, expected_names, hull):
    pieces = [[] for _ in names]
    for model, membership in scaled:
        for vertex, slots in zip(model["vertices"], membership, strict=True):
            point = tuple(map(Fraction, vertex))
            for slot in slots:
                pieces[slot].append(point)

    guarded = {}
    for route in json.loads(path.read_bytes()):
        triangle = [tuple(map(Fraction, point)) for point in route["triangle"]]
        travel = tuple(map(Fraction, route["travel"]))
        swept = triangle + [
            tuple(a - b for a, b in zip(point, travel, strict=True)) for point in triangle
        ]
        distance = separating_planes(pieces, swept, route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100,
                f"changed {hull} route clearance")
        require(route["name"] not in guarded, f"duplicate {hull} route")
        guarded[route["name"]] = distance
    require(set(guarded) == expected_names, f"missing {hull} route")
    return guarded


def verify_original_routes(source, source_id, hull, inventory, overlaps, routes):
    _, _, _, models, bindings = source.load_source()
    _, _, _, _, names, scaled = source.collision_inputs()
    streams = source.prepare()
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((source.ORIGINAL / name).read_bytes() == streams[name],
                f"changed {source_id} proof input: {name}")

    owners = bindings[1:]
    fixed, wells, arcs = verify_candidate(
        source.ORIGINAL / "GENERATED-COLLISION.json", models[1:], owners, inventory, hull
    )
    scaled_models = [model for model, _ in scaled[1:]]
    contacts = verify_contacts(source.INTEGRATION, scaled_models, owners, overlaps, hull)
    clearance = verify_routes(source.INTEGRATION / "CONTACT-CANDIDATE.json", names, scaled, routes, hull)
    return {
        "clearanceMillimetres": clearance,
        "originalOverlaps": contacts,
        "unchangedNativeParts": fixed,
        "recessedNativeWells": wells,
        "retainedArcs": arcs,
    }


def section(model, owner):
    start = owner["vertexStart"]
    faces = slice(owner["faceStart"], owner["faceStart"] + owner["faceCount"])
    return (
        model["vertices"][start:start + owner["vertexCount"]],
        [[index - start for index in face] for face in model["faces"][faces]],
        model["faceMaterials"][faces],
        model["faceTextures"][faces],
    )


def strictly_inside_tetra(points):
    a, b, c, d, inner = [tuple(map(Fraction, point)) for point in points]

    def determinant(u, v, w):
        return (u[0] * (v[1] * w[2] - v[2] * w[1])
                - u[1] * (v[0] * w[2] - v[2] * w[0])
                + u[2] * (v[0] * w[1] - v[1] * w[0]))

    def relative(point):
        return tuple(x - y for x, y in zip(point, a, strict=True))

    u, v, w, x = map(relative, (b, c, d, inner))
    volume = determinant(u, v, w)
    if not volume:
        return False
    weights = (determinant(x, v, w) / volume, determinant(u, x, w) / volume,
               determinant(u, v, x) / volume)
    return all(weight > 0 for weight in weights) and sum(weights) < 1


def verify_closed_component(component, expected_euler, hull):
    points, faces, _, _ = component
    edges = Counter((a, b) for x, y, z in faces for a, b in ((x, y), (y, z), (z, x)))
    require(len(points) - len(edges) // 2 + len(faces) == expected_euler
            and all(count == edges[(b, a)] == 1 for (a, b), count in edges.items()),
            f"changed {hull} closed component")


def verify_well(before, after, ids, hull):
    require(len(ids) == len(set(ids)) == 5 and all(0 <= index < 4 for index in ids[:3])
            and 8 <= ids[3] < 12 and 4 <= ids[4] < 8 and len(after[1]) == 6,
            f"changed {hull} well source selection")
    require(after[0] == [before[0][index] for index in ids] and strictly_inside_tetra(after[0]),
            f"{hull} recessed vertex or backing changed")
    require(len(set(after[2][:3])) == 1 and after[2][0] == before[2][16]
            and all(material == before[2][0] for material in after[2][3:]),
            f"{hull} well lost its recessed material")


def verify_candidate(path, models, owners, expected, hull):
    record = json.loads(path.read_bytes())
    selections = record["selectedSourceVertexIndices"]
    wells = record["recessedWellSelections"]
    arcs = record["arcSourceVertexIndices"]
    original, candidate = models
    fixed = 0
    for old, new in zip(*owners, strict=True):
        index = str(old["index"])
        before = section(original, old)
        after = section(candidate, new)
        require((old["name"], old["creatorMethod"]) == (new["name"], new["creatorMethod"]),
                f"changed {hull} part order")
        require(set(before[2]) == set(after[2]), f"changed {hull} part materials")
        closed_arc = index in arcs and len(before[1]) == 2 * len(before[0])
        expected_euler = 0 if closed_arc else 2
        verify_closed_component(before, expected_euler, hull)
        verify_closed_component(after, expected_euler, hull)

        if index in arcs:
            ids = arcs[index]
            require(len(set(ids)) == len(ids) and after[0] == [before[0][i] for i in ids],
                    "changed arc source vertices")
        elif index in wells:
            verify_well(before, after, wells[index], hull)
        elif index in selections:
            ids = selections[index]
            require(sorted(set(ids)) == ids and 0 <= ids[0] <= ids[-1] < len(before[0])
                    and after[0] == [before[0][i] for i in ids],
                    f"changed {hull} loft source selection")
        else:
            require(before == after, f"changed {hull} fixed support")
            fixed += 1
    require(CandidateInventory(fixed=fixed, wells=len(wells), lofts=len(selections)) == expected,
            f"wrong {hull} part inventory")
    return fixed, len(wells), len(arcs)


def part_triangles(model, parts):
    return [
        [[tuple(map(Fraction, model["vertices"][index])) for index in face]
         for face in model["faces"][part["faceStart"]:part["faceStart"] + part["faceCount"]]]
        for part in parts
    ]


def verify_contacts(integration, models, owners, expected, hull):
    original_parts, candidate_parts = map(part_triangles, models, owners)
    contacts = set()
    for row in json.loads((integration / "RETAINED-OVERLAPS.json").read_bytes()):
        pair = tuple(row["parts"])
        point = tuple(map(Fraction, row["pointMetres"]))
        for faces, key in ((original_parts, "hitCountsAboveBelow"),
                           (candidate_parts, "candidateHitCountsAboveBelow")):
            hit_counts = [list(inside_y(point, faces[index])) for index in pair]
            require(hit_counts == row[key] and all(count % 2 for hit in hit_counts for count in hit),
                    f"changed {hull} original overlap")
        require(pair not in contacts, f"duplicate {hull} overlap")
        contacts.add(pair)
    require(contacts == expected, f"missing {hull} overlap")

    survey = json.loads((integration / "CANDIDATE-TOPOLOGY-SURVEY.json").read_bytes())
    require(not survey["missingMeasuredOverlaps"] and not survey["additionalMeasuredOverlaps"],
            f"changed {hull} overlap inventory")
    surveyed_contacts = {tuple(row["parts"]) for row in survey["candidateTopology"]["interiorOverlaps"]}
    require(surveyed_contacts == contacts, f"inconsistent {hull} candidate survey")
    return sorted(contacts)
