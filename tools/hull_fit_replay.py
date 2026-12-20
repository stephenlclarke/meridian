"""Shared numerical replay for independently authored split-support hulls."""
from fractions import Fraction
from math import isqrt

import numpy as np

import measure_goshawk_surface_fit as fit
from hull_contact_geometry import require
from vulture_mk_i_exact_fit import TriangleIndex, bound_fan, full_upper, grid_index


def certified_piece(vertices, ids, faces, label):
    faces = np.asarray(faces, dtype=np.int64)
    local = np.searchsorted(ids, faces)
    require(len(local) > 0 and np.all(local < len(ids)) and np.array_equal(ids[local], faces),
            f'Wrong source group in {label}')
    bound_fan(vertices[ids], local)
    triangles = vertices[faces]
    normals = np.cross(triangles[:, 1] - triangles[:, 0], triangles[:, 2] - triangles[:, 0])
    normals /= np.linalg.norm(normals, axis=1)[:, None]
    return {'vertices': vertices[ids], 'sourceIds': ids, 'normals': normals, 'triangles': triangles}


def exposed_lower(summary, pieces, triangles, scale, hull):
    authored = summary['largestSample']
    vertices = authored['supportFacetGlobalVertices']
    (piece,) = (group for group in pieces.values() if vertices[0] in group['sourceIds'])
    source_ids = piece['sourceIds']
    ids = np.searchsorted(source_ids, vertices)
    require(np.all(ids < len(source_ids)) and source_ids[ids].tolist() == vertices,
            f'Witness facet crosses {hull} groups')
    weights = authored['supportFacetWeightNumeratorsOver12']
    cloud, _ = fit.dyadic(np.vstack((piece['vertices'][ids], piece['vertices'])))
    normal = fit.cross(fit.sub(cloud[1], cloud[0]), fit.sub(cloud[2], cloud[0]))
    require(any(normal) and all(fit.dot(normal, fit.sub(p, cloud[0])) <= 0 for p in cloud[3:]),
            f'Witness facet does not support {hull}')
    require(min(weights) >= 0 and sum(weights) == 12, f'Invalid {hull} witness weights')
    samples = tuple(np.asarray([value]) for value in (authored['point'], ids, weights))
    result = {'metres': authored['metres']}
    fit.certify_exposed_sample(result, 0, samples, piece, pieces.values(), (triangles, scale))
    return result['certifiedLowerMillimetres']


def piece_upper(index, triangles, target):
    bound = full_upper(index, triangles, target)
    if bound <= target:
        return bound
    # The two midpoint splits add at most one millimetre of binary64 rounding
    # for coordinates below 32 m, in addition to the usual integer-grid guard.
    refined = fit.split(fit.split(triangles))
    return min(bound, full_upper(index, refined, target - 1) + 1)


def certify_surface(vertices, meshes, pieces, original, hull):
    _, scale, triangles = fit.integer_source(vertices, meshes)
    result = {}
    for lod, (_, mesh) in meshes.items():
        summary = original[lod]
        target = summary['fullUpperMillimetres']
        index = grid_index(mesh)
        uppers = {name: piece_upper(index, piece['triangles'], target) for name, piece in pieces.items()}
        upper = max(uppers.values())
        require(upper <= target, f'Uncertified {hull} {lod} upper bound')
        result[lod] = {
            'strictExposedLowerMillimetres': exposed_lower(summary, pieces, triangles[lod], scale, hull),
            'completeUpperMillimetres': upper,
            'pieceUpperMillimetres': uppers,
        }
    return result


def exact_original_difference(vertices, meshes, ranges):
    exact, scale, triangles = fit.integer_source(vertices, meshes)
    result = {}
    for target, ids in ranges:
        index = TriangleIndex(triangles[target])

        def candidate(vertex, index=index):
            distance, faces = index.nearest(exact[vertex])
            return Fraction(*distance), vertex, faces

        distance, vertex, faces = max(map(candidate, ids), key=lambda row: row[0])
        metres_squared = distance / scale**2
        lower = isqrt(metres_squared.numerator * 1_000_000 // metres_squared.denominator) - 1
        fit.verify_lower(exact[vertex], triangles[target], scale, lower)
        result[target] = {'oppositeSourceVertex': vertex, 'nearestFaces': faces, 'strictLowerMillimetres': lower}
    return result


def audited_pieces(vertices, names, groups):
    pieces = []
    for ids, name in zip(groups, names, strict=True):
        unique, first = np.unique(vertices[ids], axis=0, return_index=True)
        try:
            piece = fit.audit_fan(unique)
        except AssertionError as error:
            raise ValueError('geometry audit could not certify ' + name) from error
        piece['sourceIds'] = ids[first]
        pieces.append(piece)
    return pieces


def compare_piece(piece, pieces, meshes, targets, witnesses):
    samples = fit.exposed_samples(piece, pieces)
    comparisons = {}
    for lod, (_, mesh) in meshes.items():
        row, index = fit.worst_sample(mesh, samples[0])
        if row is not None:
            witnesses[lod].append((row, index, samples, piece))
        comparisons[lod] = {
            'largestExposedSample': row,
            'fullPieceSurfaceUpperMillimetres': fit.certified_upper(mesh, piece, targets[lod]),
        }
    return len(samples[0]), comparisons


def measured_surface(vertices, names, groups, meshes, targets, hull):
    pieces = audited_pieces(vertices, names, groups)
    _, scale, exact = fit.integer_source(vertices, meshes)
    witnesses = {key: [] for key in meshes}
    rows = []
    for name, piece in zip(names, pieces, strict=True):
        count, comparisons = compare_piece(piece, pieces, meshes, targets, witnesses)
        rows.append({'piece': name, 'exposedSamples': count, 'sourceComparisons': comparisons})
    summary = {}
    for key, candidates in witnesses.items():
        first = sorted(candidates, key=lambda row: -row[0]['metres'])[:2]
        for row, index, samples, piece in first:
            fit.certify_exposed_sample(row, index, samples, piece, pieces, (exact[key], scale))
        upper = max(row['sourceComparisons'][key]['fullPieceSurfaceUpperMillimetres'] for row in rows)
        summary[key] = {'largestSample': first[0][0], 'fullUpperMillimetres': upper}
    return {'hull': hull, 'nominalPaddingMetres': .02, 'summary': summary, 'pieces': rows}


def measured_original_difference(vertices, meshes, ranges):
    exact, scale, triangles = fit.integer_source(vertices, meshes)
    result = {}
    for key, source in ranges:
        ids = np.asarray(source)
        _, distances, faces = fit.nearest(meshes[key][1], vertices[ids])
        at = distances.argmax()
        vertex = int(ids[at])
        lower = int(distances[at] * 1000) - 1
        fit.verify_lower(exact[vertex], triangles[key], scale, lower)
        result[key] = {'mandatoryOppositeSourceVertex': vertex, 'nearestFace': int(faces[at]),
                           'sampledMetres': float(distances[at]), 'strictLowerMillimetres': lower}
    return result
