"""Prove the original Carabao bay rails and repeated clear spacing."""

from fractions import Fraction

from hull_contact_geometry import require


def flush_faces(vertices, faces, membership, point, directions, hull):
    x, y, z = point
    found = {}
    for index, face in enumerate(faces):
        slot = membership[face[0]]
        if slot not in directions or not all(membership[i] == slot and vertices[i][1] == y for i in face):
            continue
        a, b, c = [vertices[i] for i in face]
        outward = (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2])
        if not all(((q[2] - p[2]) * (x - p[0]) - (q[0] - p[0]) * (z - p[2])) * outward > 0
                   for p, q in ((a, b), (b, c), (c, a))):
            continue
        require(outward * directions[slot] > 0 and slot not in found, f"wrong {hull} rail orientation")
        found[slot] = index
    return found


def prove_rail_contacts(vertices, faces, membership, names, layout):
    y = Fraction(11, 2)
    result = {}
    for side, sign in (("port", -1), ("starboard", 1)):
        x = sign * Fraction(1213, 100)
        rail = names.index(f"{side}-rail")
        require(all(membership[corner] != rail for face in faces[layout.detail_faces:] for corner in face),
                f"{layout.hull} rail appeared in the original native mesh")
        for number, position in enumerate((-243, -73, 97, 272), 1):
            z = Fraction(position, 10)
            bay_name = f"{side}-bay-{number}"
            bay = names.index(bay_name)
            directions = {bay: 1, rail: -1}
            found = flush_faces(vertices, faces[:layout.detail_faces], membership, (x, y, z), directions, layout.hull)
            require(set(found) == set(directions), f"missing {layout.hull} flush rail contact")
            result[bay_name] = {"pointMetres": [float(x), float(y), float(z)],
                                "detailedFaces": {names[slot]: index for slot, index in found.items()}}
    return result

def interbay_spacing(vertices, membership, names, hull):
    pieces = [[] for _ in names]
    for slot, vertex in zip(membership, vertices, strict=True):
        pieces[slot].append(vertex)
    spacing = {}
    for side in ("port", "starboard"):
        for number in range(1, 4):
            first, second = (pieces[names.index(f"{side}-bay-{i}")] for i in (number, number + 1))
            distance = min(point[2] for point in second) - max(point[2] for point in first)
            require(distance == 4, f"changed {hull} original interbay spacing")
            spacing[f"{side}-interbay-{number}"] = 4000
    return spacing
