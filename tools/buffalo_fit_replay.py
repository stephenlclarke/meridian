"""Load the authored Buffalo metre meshes for independent surface certification."""
import json

import numpy as np
import trimesh

from buffalo_source_geometry import DETAIL


def load(folder):
    points, triangles = DETAIL[:2]
    vertices = np.frombuffer((folder / "source.vertices").read_bytes(), dtype="<f8", offset=16).reshape(-1, 3)
    faces = np.frombuffer((folder / "source-triangles.bin").read_bytes(), dtype="<u4").reshape(-1, 3)
    membership = np.frombuffer((folder / "source-piece-membership.bin").read_bytes(), dtype="u1")
    names = json.loads((folder / "PIECES.json").read_bytes())["pieces"]
    groups = [np.flatnonzero(membership == index) for index in range(len(names))]
    meshes = {
        "detailed": (0, trimesh.Trimesh(vertices[:points], faces[:triangles], process=False)),
        "nativeCandidate": (points, trimesh.Trimesh(vertices[points:], faces[triangles:] - points, process=False)),
    }
    return vertices, names, groups, meshes
