"""Authenticate contact fixtures, then replay shared exact station and joint controls."""
from fractions import Fraction
import hashlib
import struct
import tomllib

from hull_contact_geometry import (GUARD_MM, bounds, inside_y, lip_intersection, points,
                                   require, separating_planes, station_clearance)


def pinned_inputs(root, names, fixture):
    result = {}
    for name in names:
        blob = (root / name).read_bytes()
        require(hashlib.sha256(blob).hexdigest() == fixture['sourcePins'][name], 'changed contact input: ' + name)
        result[name] = blob
    require(fixture['guardMillimetres'] == GUARD_MM, 'wrong certificate guard')
    return result


def support_cloud(vertex_bytes, membership, count, piece_count):
    vertices = points(vertex_bytes[16:])
    require(len(vertices) == len(membership) == count, 'wrong source point count')
    pieces = [[] for _ in range(piece_count)]
    for slot, vertex in zip(membership, vertices, strict=True):
        pieces[slot].append(vertex)
    return vertices, pieces


def open_routes(routes, pieces):
    clearances, sweeps = {}, {}
    for route in routes:
        triangle = [tuple(map(Fraction, p)) for p in route['triangle']]
        travel = tuple(map(Fraction, route['travel']))
        destination = [tuple(a - b for a, b in zip(p, travel, strict=True)) for p in triangle]
        name = route['name']
        clearances[name] = separating_planes(pieces, triangle + destination, route['axes'])
        sweeps[name] = triangle, travel
    return clearances, sweeps


def station_controls(mesh, dock, pieces, vertices):
    magic, count, faces = struct.unpack_from('<8sII', mesh)
    require(magic == b'MPHYS001' and faces == 488, 'wrong station mesh')
    split = 16 + 24 * count
    xyz = points(mesh[16:split])
    triangles = [[xyz[i] for i in face] for face in struct.iter_unpack('<3I', mesh[split:])]
    boxes = list(map(bounds, triangles))
    actor_x, travel = dock['actorX'], dock['lipCentreZ']
    aligned = station_clearance(pieces, boxes, 0, dock['alignedZ'])
    before = station_clearance(pieces, boxes, actor_x, [travel[0]] * 2)
    require(min(aligned, before) >= 978, 'wrong SH028 clear controls')
    crossing = lip_intersection(triangles[dock['face']], vertices[dock['nativeGlobalVertex']], actor_x, travel)
    return aligned, before, crossing


def joint_controls(resource, face_bytes, vertices, fixtures):
    original = tomllib.loads(resource.decode())
    detail, native = original['design'], original['nativeDesign']
    face_materials = detail['faceMaterials'] + native['faceMaterials']
    faces = [[vertices[i] for i in face] for face in struct.iter_unpack('<3I', face_bytes)]
    require(all(model['materials'][m]['colour'] & 255 == 255 for model in (detail, native)
                for m in (0, 1, 2)), 'structural joint must use original opaque materials')
    result = []
    for joint in fixtures:
        point = tuple(map(Fraction, joint['pointMetres']))
        counts = []
        for limits, material in zip(joint['faceRanges'], joint['materials'], strict=True):
            span = slice(*limits)
            require(set(face_materials[span]) == set(material), 'changed source joint material')
            counts.append(inside_y(point, faces[span]))
        result.append({'name': joint['name'], 'pointMetres': joint['pointMetres'], 'sourceFaceHitCountsAboveBelow': counts})
    return result
