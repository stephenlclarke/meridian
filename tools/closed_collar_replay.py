"""Replay original closed collars and the local groups they meet."""
from hull_contact_geometry import projected_weights, require
from import_goshawk_envelope_source import components


def local_collision_membership(model, authored, sampling, layout, slots, hull):
    major, minor = sampling
    names, collars, span_count = layout
    membership = [None] * len(model["vertices"])
    for group, source_index in zip(components(model), authored, strict=True):
        if source_index in collars:
            require(group == list(range(group[0],group[0]+major*minor)),
                    f"changed {hull} collar source grid")
            base = collars.index(source_index) * span_count
            for local,index in enumerate(group):
                span, phase = divmod(local // minor, major // span_count)
                primary = base + span
                previous = base + (span - 1) % span_count
                membership[index] = (primary,) if phase else tuple(sorted((primary, previous)))
        else:
            for index in group:
                membership[index] = (slots[names[source_index]],)
    require(all(set.intersection(*(set(membership[index]) for index in face)) for face in model["faces"]),
            f"{hull} triangle spans its local supports")
    return membership


def collar_ray_hits(triangles, x, y, z):
    hits = []
    for triangle in triangles:
        weights = projected_weights([(a, c) for a, _, c in triangle], x, z)
        if weights is None or min(weights) < 0:
            continue
        height = sum(weight * vertex[1] for weight, vertex in zip(weights, triangle, strict=True))
        require(min(weights) > 0 and height != y, "Marmot collar parity meets an edge or face")
        hits.append(height > y)
    return (sum(hits), len(hits) - sum(hits))
