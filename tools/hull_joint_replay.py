"""Replay retained detailed and native joint witnesses with exact ray tests."""
from fractions import Fraction

from verify_eagle_cruiser_geometry import inside_y


def verify_mesh_joints(bindings, source, detail_counts, require, hull,
                       expected_lods=("detailed", "native")):
    vertices, _, _, _ = source
    checked = []
    detail_vertices, detail_faces = detail_counts
    for joint in bindings:
        point = tuple(map(Fraction, joint["pointMetres"]))
        meshes = joint["originalFaces"]
        require(set(meshes) == set(expected_lods), "missing joint source mesh")
        reference = set(meshes["detailed"])
        require(all(set(parts) == reference for parts in meshes.values()), "joint solids differ by mesh")
        for lod, supports in meshes.items():
            offset = 0 if lod == "detailed" else detail_faces
            bounds = (0, detail_vertices) if lod == "detailed" else (detail_vertices, len(vertices))
            verify_mesh_supports(point, supports, source, offset, bounds, require, hull)
        checked.append(joint["name"])
    return checked


def verify_mesh_supports(point, supports, source, offset, bounds, require, hull):
    vertices, faces, membership, names = source
    require(len(supports) == 2, "joint must be shared by two source solids")
    first, last = bounds
    for name, proof in supports.items():
        start, end = (offset + i for i in proof["faceRange"])
        slot = names.index(name)
        source_indices = faces[start:end]
        require(bool(source_indices) and all(first <= i < last and membership[i] == slot
                for triangle in source_indices for i in triangle), "joint faces leave original solid")
        triangles = [[vertices[i] for i in triangle] for triangle in source_indices]
        require(list(inside_y(point, triangles)) == proof["hitCountsAboveBelow"],
                f"changed {hull} original joint")


def verify_overlap_joints(bindings, original, candidate, part_sets, archive_key, require, hull):
    contacts = set()
    for bond in bindings:
        a, b = bond["parts"]
        verified = []
        for model, parts, key in ((original, part_sets[1], archive_key),
                                  (candidate, part_sets[2], "candidateOverlap")):
            require([parts[i]["name"] for i in (a, b)] == bond["names"], f"changed {hull} joint identity")
            witness = bond[key]
            point = tuple(map(Fraction, witness["pointMetres"]))
            parity = source_part_parity(model, (parts[a], parts[b]), point)
            verified.append(parity == witness["hitCountsAboveBelow"])
        require(all(verified), f"changed {hull} original overlap")
        contacts.add((a, b))
    return contacts


def source_part_parity(model, parts, point):
    parity = []
    for part in parts:
        first = part["faceStart"]
        end = first + part["faceCount"]
        faces = [[tuple(map(Fraction, model["vertices"][i])) for i in row]
                 for row in model["faces"][first:end]]
        parity.append(list(inside_y(point, faces)))
    return parity


def nozzle_contact_faces(source, span, point, directions, require, hull):
    vertices, faces, membership = source
    start, end = span
    x, y, z = point
    found = {}
    for index in range(start, end):
        face = faces[index]
        slot = membership[face[0]]
        if slot not in directions or not all(membership[i] == slot and vertices[i][2] == z for i in face):
            continue
        a, b, c = [vertices[i] for i in face]
        outward = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        if not all(((q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])) * outward > 0
                   for p, q in ((a, b), (b, c), (c, a))):
            continue
        require(outward * directions[slot] > 0 and slot not in found, f"wrong {hull} nozzle cap orientation")
        found[slot] = index - start
    require(set(found) == set(directions), f"missing original {hull} nozzle cap contact")
    return found
