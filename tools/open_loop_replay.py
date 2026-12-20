"""Replay the shared open-loop assembly using each hull's own source records."""
from bisect import bisect_right
from collections import Counter

from banteng_art_mesh import group_labels
from hull_contact_geometry import require


OPEN_CURVED_LOOP = "open curved loop"


def support_inputs(references, parts, ring_sampling, arc_spans, scale, hull):
    labels = [group_labels(mesh, records) for mesh, records in zip(references, parts, strict=True)]
    ordinary = tuple(dict.fromkeys(
        label for values in labels for label in values if label[0] != OPEN_CURVED_LOOP
    ))
    counts = Counter(label[0] for label in ordinary)
    names = [f"open arc span {i+1}" for i in range(arc_spans)] + [
        label if counts[label] == 1 else f"{label} [{number}]" for label, number in ordinary
    ]
    slots = {label: i for i, label in enumerate(ordinary, arc_spans)}
    require(len(names) == len(set(names)) == 37, f"changed {hull} support inventory")
    meshes = []
    for mesh, records, group_names, (major, minor) in zip(references, parts, labels, ring_sampling, strict=True):
        require(records[0]["name"] == OPEN_CURVED_LOOP and records[0]["vertexCount"] == major*minor,
                f"wrong {hull} closed-loop inventory")
        limits = [(i*(major-1)+arc_spans//2)//arc_spans for i in range(arc_spans+1)]
        members = []
        for i, label in enumerate(group_names):
            if label[0] == OPEN_CURVED_LOOP:
                row = i // minor
                group = min(bisect_right(limits,row)-1,arc_spans-1)
                is_seam = 0 < group and row == limits[group]
                members.append((group-1,group) if is_seam else (group,))
            else:
                members.append((slots[label],))
        require(all(set.intersection(*(set(members[i]) for i in tri)) for tri in mesh["faces"]),
                f"{hull} source triangle crosses collision supports")
        meshes.append((dict(mesh, vertices=[[a*float(scale) for a in point] for point in mesh["vertices"]]), members))
    require([len(mesh["vertices"]) for mesh, _ in meshes] == [1460, 488, 284], f"changed {hull} vertices")
    require(sum(len(row)==2 for _, membership in meshes for row in membership) == 264,
            f"changed {hull} shield seams")
    return names, meshes
