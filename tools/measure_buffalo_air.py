"""Replay the independent measured fit of both original Buffalo meshes."""
from collections import Counter
from itertools import combinations, pairwise
import json

import numpy as np

from buffalo_fit_replay import load
from hull_fit_replay import compare_piece
import measure_goshawk_surface_fit as fit
from prepare_buffalo_geometry import FOLDER


def exact_small_fan(vertices):
    # The tilted eight-point right bracket is nearly coplanar in floating Qhull.
    # Enumerate its exact binary64 support facets and verify their closed outward fan.
    points, _ = fit.dyadic(vertices)
    center = tuple(map(sum, zip(*points)))
    faces, normals = [], []
    edges = Counter()
    for a, b, c in combinations(range(len(points)), 3):
        normal = fit.cross(fit.sub(points[b], points[a]), fit.sub(points[c], points[a]))
        h = fit.dot(normal, points[a])
        offset = h * len(points) - fit.dot(normal, center)
        if not offset:
            continue
        if offset < 0:
            b, c = c, b
            normal = tuple(-x for x in normal)
            h = -h
        if max(fit.dot(normal, point) for point in points) != h:
            continue
        unit = np.asarray(normal, dtype=float)
        normals.append(unit / np.linalg.norm(unit))
        faces.append((a,b,c))
        for edge in pairwise((a,b,c,a)):
            edges[edge] += 1
    assert faces and all(count == edges[(b,a)] == 1 for (a,b),count in edges.items())
    normals = np.array(normals)
    return {
        'vertices':vertices, 'triangles':vertices[faces], 'supportFaces':list(zip(faces,normals)),
        'normals':normals, 'offsets':(vertices@normals.T).max(axis=0),
        'min':vertices.min(axis=0)-.02, 'max':vertices.max(axis=0)+.02,
    }


def measure():
    vertices, names, groups, meshes = load(FOLDER)
    pieces = []
    for name, ids in zip(names, groups, strict=True):
        unique, first = np.unique(vertices[ids], axis=0, return_index=True)
        fan = exact_small_fan if name == "right-thruster-bracket" else fit.audit_fan
        piece = fan(unique)
        piece["sourceIds"] = ids[first]
        pieces.append(piece)
    _, scale, exact = fit.integer_source(vertices, meshes)
    targets = {"detailed": 1800, "nativeCandidate": 3000}
    witnesses = {kind: [] for kind in meshes}
    rows = []
    for name, piece in zip(names, pieces, strict=True):
        count, comparisons = compare_piece(piece, pieces, meshes, targets, witnesses)
        rows.append({'piece': name, 'exposedSamples': count, 'sourceComparisons': comparisons})
    summary = {}
    for kind, candidates in witnesses.items():
        first = sorted(candidates, key=lambda witness: -witness[0]["metres"])[:2]
        for row, index, samples, piece in first:
            fit.certify_exposed_sample(row, index, samples, piece, pieces, (exact[kind], scale))
        upper = max(row["sourceComparisons"][kind]["fullPieceSurfaceUpperMillimetres"] for row in rows)
        summary[kind] = {'largestSample': first[0][0], 'fullUpperMillimetres': upper}
    return {'hull': "SH013", 'nominalPaddingMetres': .02, 'summary': summary, 'pieces': rows}


if __name__ == "__main__":
    print(json.dumps(measure(), indent=2))
