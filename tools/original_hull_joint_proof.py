"""Replay source-bound route clearance and interior joint witnesses."""

from dataclasses import dataclass
from fractions import Fraction
import json
import struct

from dzo_collar_support import swept_triangle
from hull_contact_geometry import inside_y, points, require, separating_planes


@dataclass(frozen=True)
class OriginalHullLayout:
    identity: str
    hull: str
    detail_vertices: int
    detail_faces: int
    routes: int
    joints: int


def verify_clearances(routes, names, vertices, membership, layout):
    pieces = [[] for _ in names]
    for slot, vertex in zip(membership, vertices, strict=True):
        pieces[slot].append(vertex)
    clearances = {}
    for route in routes:
        distance = separating_planes(pieces, swept_triangle(route), route["axes"])
        require(distance == route["clearanceMillimetres"] and distance > 100, f"changed {layout.hull} sweep")
        clearances[route["name"]] = distance
    require(len(clearances) == len(routes) == layout.routes, f"wrong {layout.hull} route count")
    return clearances


def verify_joint_supports(point, supports, lod, faces, vertices, membership, names, layout):
    require(len(supports) == 2, "joint must be shared by two source solids")
    if lod == "detailed":
        offset, first, last = 0, 0, layout.detail_vertices
    else:
        offset, first, last = layout.detail_faces, layout.detail_vertices, len(vertices)
    for name, proof in supports.items():
        start, end = (offset + index for index in proof["faceRange"])
        slot = names.index(name)
        source_indices = faces[start:end]
        require(bool(source_indices) and all(first <= index < last and membership[index] == slot
                for triangle in source_indices for index in triangle), "joint faces leave original solid")
        triangles = [[vertices[index] for index in triangle] for triangle in source_indices]
        hits = inside_y(point, triangles, ray_subject="joint", joint_subject="joint")
        require(list(hits) == proof["hitCountsAboveBelow"], f"changed {layout.hull} original joint")


def verify_joints(bindings, faces, vertices, membership, names, layout, *,
                  source_lods=frozenset(("detailed", "native"))):
    checked = []
    for joint in bindings:
        point = tuple(map(Fraction, joint["pointMetres"]))
        original_faces = joint["originalFaces"]
        require(set(original_faces) == source_lods, "missing joint source mesh")
        detailed = set(original_faces["detailed"])
        require(all(set(parts) == detailed for parts in original_faces.values()), "joint solids differ by mesh")
        for lod, supports in original_faces.items():
            verify_joint_supports(point, supports, lod, faces, vertices, membership, names, layout)
        checked.append(joint["name"])
    require(len(set(checked)) == len(checked) == layout.joints, f"wrong {layout.hull} original joint count")
    return checked


def load_original_contact_geometry(original, derived, layout):
    for name in ("source.vertices", "source-triangles.bin", "source-piece-membership.bin"):
        require((original / name).read_bytes() == derived[name], f"changed {layout.identity} proof input: {name}")
    names = json.loads(derived["PIECES.json"])["pieces"]
    vertices = points(derived["source.vertices"][16:])
    membership = derived["source-piece-membership.bin"]
    faces = list(struct.iter_unpack("<3I", derived["source-triangles.bin"]))
    return faces, vertices, membership, names


def verify_original_contacts(original, integration, derived, layout):
    faces, vertices, membership, names = load_original_contact_geometry(original, derived, layout)
    routes = json.loads((integration / "CONTACT-CANDIDATE.json").read_bytes())
    clearances = verify_clearances(routes, names, vertices, membership, layout)
    bindings = json.loads((integration / "ORIGINAL-JOINTS.json").read_bytes())
    checked = verify_joints(bindings, faces, vertices, membership, names, layout)
    return {"clearanceMillimetres": clearances, "sourceJointNames": checked}
