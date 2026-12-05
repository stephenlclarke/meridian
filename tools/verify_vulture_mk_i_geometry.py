"""Replay exact SH037 hull openings, source joints and original SH028 station controls."""
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import struct
import sys
import tomllib

from hull_contact_geometry import (
    GUARD_MM, bounds, inside_y, lip_intersection, points, projected_weights,
    separating_planes, station_clearance,
)
from prepare_vulture_mk_i_geometry import DETAIL, NATIVE, PIECES, document, require


ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh037-vulture-mk-i'
FOLDER = 'assets/fleet/sh037/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def cross_section_hits(triangles, axis, section):
    coordinates = [i for i in range(3) if i != axis]
    hits = []
    for triangle in triangles:
        projected = [tuple(point[i] for i in coordinates) for point in triangle]
        weights = projected_weights(projected, *section)
        if weights is None or min(weights) < 0:
            continue
        require(min(weights) > 0, 'backing ray hits an original edge')
        hits.append(sum(weight * point[axis] for weight, point in zip(weights, triangle, strict=True)))
    return sorted(hits)


def glazing_backing(config, faces, materials):
    slices = [slice(*span) for span in config['faces']]
    require([set(materials[s]) for s in slices] == [{3}, {4}, {3}, {4}],
            'cockpit backing precedes a changed original material')
    results = []
    for ray in config['rays']:
        for name, (shell, belt) in zip(('detailed', 'originalNative'),
                                       (slices[:2], slices[2:]), strict=True):
            section = list(map(Fraction, ray['crossSection']))
            inner = cross_section_hits(faces[shell], ray['axis'], section)
            outer = cross_section_hits(faces[belt], ray['axis'], section)
            require(len(inner) == 2 and len(outer) == 4
                    and outer[0] < outer[1] < inner[0] < inner[1] < outer[2] < outer[3],
                    'original viewing belt lacks opaque backing at the cross section')
            gaps = [float(inner[0] - outer[1]), float(outer[2] - inner[1])]
            results.append({'mesh': name, 'axis': ray['axis'], 'recessMetres': gaps})
    require(len(results) == 4, 'missing original cockpit backing directions')
    return results


def indexed_triangles(vertices, faces):
    return [[vertices[i] for i in indices] for indices in struct.iter_unpack('<3I', faces)]


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = {}
    for name in (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION):
        blob = (ROOT / name).read_bytes()
        require(hashlib.sha256(blob).hexdigest() == data['sourcePins'][name], 'changed contact input: ' + name)
        frozen[name] = blob
    require(data['guardMillimetres'] == GUARD_MM, 'wrong certificate guard')
    vertices = points(frozen[POINTS][20:])
    source_count = DETAIL[0] + NATIVE[0]
    require(len(vertices) == len(frozen[MEMBERSHIP]) > source_count, 'wrong source point count')
    pieces = [[] for _ in PIECES]
    for slot, point in zip(frozen[MEMBERSHIP][source_count:], vertices[source_count:], strict=True):
        pieces[slot].append(point)
    clearances = {}
    for route in data['routes']:
        triangle = [tuple(map(Fraction, p)) for p in route['triangle']]
        travel = tuple(map(Fraction, route['travel']))
        sweep = triangle + [tuple(a - b for a, b in zip(p, travel, strict=True)) for p in triangle]
        clearances[route['name']] = separating_planes(pieces, sweep, route['axes'])
    require(len(clearances) == 6 and min(clearances.values()) >= 100, 'a SH037 swept channel closes')

    mesh = frozen[STATION]
    magic, vc, fc = struct.unpack_from('<8sII', mesh)
    require(magic == b'MPHYS001' and fc == 488, 'wrong station mesh')
    finish = 16 + 24 * vc
    xyz = points(mesh[16:finish])
    station = indexed_triangles(xyz, mesh[finish:])
    boxes = list(map(bounds, station))
    dock = data['station']
    aligned = station_clearance(pieces, boxes, 0, dock['alignedZ'])
    before = station_clearance(pieces, boxes, dock['actorX'], [dock['lipCentreZ'][0]] * 2)
    require(min(aligned, before) >= 978, 'wrong SH028 clear controls')
    crossing = lip_intersection(station[dock['face']], vertices[dock['nativeGlobalVertex']],
                                dock['actorX'], dock['lipCentreZ'])

    original = tomllib.loads(frozen[RESOURCE].decode())
    detail, native = original['design'], original['nativeDesign']
    face_materials = detail['faceMaterials'] + native['faceMaterials']
    faces = indexed_triangles(vertices, frozen[FACES])
    require(all(model['materials'][m]['colour'] & 255 == 255 for model in (detail, native)
                for m in (0, 3)), 'structural joint must use original opaque materials')
    joints = []
    for joint in data['originalJoints']:
        point = tuple(map(Fraction, joint['pointMetres']))
        counts = []
        for limits, material in zip(joint['faceRanges'], joint['materials'], strict=True):
            span = slice(*limits)
            require(set(face_materials[span]) == set(material), 'changed source joint material')
            counts.append(inside_y(point, faces[span]))
        joints.append({'name': joint['name'], 'pointMetres': joint['pointMetres'],
                       'sourceFaceHitCountsAboveBelow': counts})
    require(len(joints) == 5, 'missing original shoulder or cockpit overlap')
    backing = glazing_backing(data['glazingBacking'], faces, face_materials)
    solid = data['sourceSolidContacts']
    require(len(solid) == 3 and len({frozen[MEMBERSHIP][i] for i in solid}) == 3,
            'missing a solid original hull control')
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceSolidContactsMetres': [list(map(float, vertices[i])) for i in solid],
            'originalJoints': joints, 'originalGlazingBacking': backing}


if __name__ == '__main__':
    sys.stdout.buffer.write(document(verify()))
