"""Preserve each original Dzo collar triangle with overlapping local supports."""

from fractions import Fraction
import json
import struct

from hull_contact_geometry import inside_y, require

COLLARS = tuple(f"{side}-{end}-collar" for side in ("port", "starboard") for end in ("aft", "forward"))
SPAN_COUNT = 8
ABSENT = 255


def collar_spans(indices, detailed_count, count=SPAN_COUNT):
    all_indices = [int(index) for index in indices]
    vertices = ([i for i in all_indices if i < detailed_count], [i for i in all_indices if i >= detailed_count])
    spans = [[] for _ in range(count)]
    for rings, width, major in zip(vertices, (12, 4), (64, 8), strict=True):
        if len(rings) != width * major or major % count:
            raise ValueError("Unexpected original Dzo collar sampling")
        step = major // count
        for span, vertex_ids in enumerate(spans):
            for ring in range(span * step, (span + 1) * step + 1):
                first = (ring % major) * width
                vertex_ids.extend(rings[first:first + width])
    return [sorted(indices) for indices in spans]


def collision_geometry(names, membership, triangles, detailed_count):
    groups = {}
    for slot, name in enumerate(names):
        indices = [i for i, value in enumerate(membership) if value == slot]
        if name in COLLARS:
            for span, vertices in enumerate(collar_spans(indices, detailed_count), 1):
                groups[f"{name}-span-{span}"] = vertices
        else:
            groups[name] = indices

    slots = [[] for _ in membership]
    for slot, indices in enumerate(groups.values()):
        for index in indices:
            slots[index].append(slot)
    if len(groups) != len(names) + 4 * (SPAN_COUNT - 1) or not all(1 <= len(row) <= 2 for row in slots):
        raise ValueError("Unexpected Dzo collision support inventory")
    if sum(len(row) == 2 for row in slots) != 512:
        raise ValueError("Unexpected Dzo collar seam inventory")
    if not all(set.intersection(*(set(slots[i]) for i in face)) for face in triangles):
        raise ValueError("An original Dzo triangle crosses the selected supports")
    packed = bytes(slot for row in slots for slot in (row if len(row) == 2 else [row[0], ABSENT]))
    return list(groups), packed

def original_joint_names(bindings, names, vertices, faces, membership, detail_counts, hull):
    """Check each joint against both complete original indexed solids."""
    detail_vertices, detail_faces = detail_counts
    checked = []
    for joint in bindings:
        point = tuple(map(Fraction, joint["pointMetres"]))
        face_sets = joint["originalFaces"]
        require(set(face_sets) == {"detailed", "native"}, "missing joint source mesh")
        require(set(face_sets["detailed"]) == set(face_sets["native"]), "joint solids differ by mesh")
        for lod, supports in face_sets.items():
            require(len(supports) == 2, "joint must be shared by two source solids")
            offset = 0 if lod == "detailed" else detail_faces
            first, last = (0, detail_vertices) if lod == "detailed" else (detail_vertices, len(vertices))
            for name, proof in supports.items():
                start, end = (offset + index for index in proof["faceRange"])
                slot = names.index(name)
                indices = faces[start:end]
                require(bool(indices) and all(
                    first <= index < last and membership[index] == slot
                    for face in indices for index in face
                ), "joint faces leave original solid")
                triangles = [[vertices[index] for index in face] for face in indices]
                require(list(inside_y(point, triangles)) == proof["hitCountsAboveBelow"],
                        f"changed {hull} original joint")
        checked.append(joint["name"])
    return checked


def collar_cloud(derived, vertices, faces, piece_count, seam_count, hull):
    """Check each split collar face still belongs to a complete original span."""
    names = json.loads(derived["COLLISION-PIECES.json"])["pieces"]
    collisions = [[] for _ in names]
    memberships = list(struct.iter_unpack("<2B", derived["collision-piece-membership.bin"]))
    require(len(collisions) == piece_count and sum(second != ABSENT for _, second in memberships) == seam_count,
            f"wrong {hull} local collar spans")
    for point, pair in zip(vertices, memberships, strict=True):
        for group in pair:
            if group != ABSENT:
                collisions[group].append(point)
    require(all(
        any(slot != ABSENT and all(slot in memberships[index] for index in face)
            for slot in memberships[face[0]]) for face in faces
    ), f"uncovered {hull} source faces")
    return collisions


def swept_triangle(route):
    triangle = [tuple(map(Fraction, point)) for point in route["triangle"]]
    travel = tuple(map(Fraction, route["travel"]))
    return triangle + [tuple(a - b for a, b in zip(point, travel, strict=True)) for point in triangle]
