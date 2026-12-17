"""Replay exact SH016 aperture, collar, cockpit and original SH028 contact controls."""
from fractions import Fraction
import json
from pathlib import Path
import struct
import tomllib

from hull_contact_geometry import inside_y, lip_intersection, points, require, separating_planes
from hull_contact_replay import open_routes, pinned_inputs, station_controls
from prepare_mole_miner_geometry import DETAIL, NATIVE, PIECE_COUNT

__all__ = ["INTEGRATION", "ROOT", "inside_y", "lip_intersection", "separating_planes", "verify"]


ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh016-mole-miner'
FOLDER = 'assets/fleet/sh016/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def support_indices(data):
    words = [word for word, in struct.iter_unpack('<H', data)]
    result = []
    cursor = 0
    for _ in range(PIECE_COUNT):
        end = cursor + 1 + words[cursor]
        result.append(words[cursor + 1:end])
        cursor = end
    require(cursor == len(words), 'wrong support stream length')
    return result


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = pinned_inputs(ROOT, (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION), data)
    vertices = points(frozen[POINTS][16:])
    require(len(vertices) == DETAIL[0] + NATIVE[0], 'wrong source point count')
    piece_indices = support_indices(frozen[MEMBERSHIP])
    pieces = [[vertices[i] for i in group] for group in piece_indices]
    routes = [
        {**route, 'travel': (0, 0, route['translationZ'])}
        for route in data['routes']
    ]
    clearances, _ = open_routes(routes, pieces)
    require(len(clearances) == 5 and min(clearances.values()) >= 2, 'a SH016 opening closes')
    head_contacts = data['headContacts']
    require(len(head_contacts) == 2 and all(any(i in part for part in piece_indices) for i in head_contacts),
            'missing original boring-head solid controls')

    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)

    original = tomllib.loads(frozen[RESOURCE].decode())
    detail, native = original['design'], original['nativeDesign']
    face_materials = detail['faceMaterials'] + native['faceMaterials']
    shell = [[vertices[i] for i in face] for face in struct.iter_unpack('<3I', frozen[FACES])]
    require(all(model['materials'][m]['colour'] & 255 == 255 for model in (detail, native)
                for m in (0, 2)), 'body and crossmember must be opaque')
    joint_checks = []
    for joint in data['glazingJoints']:
        point = tuple(map(Fraction, joint['pointMetres']))
        counts = []
        for limits, material in zip(joint['faceRanges'], joint['materials'], strict=True):
            span = slice(*limits)
            require(set(face_materials[span]) == {material}, 'changed source joint material')
            counts.append(inside_y(point, shell[span]))
        joint_checks.append({'name': joint['name'], 'pointMetres': joint['pointMetres'],
                             'sourceFaceHitCountsAboveBelow': counts})
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceHeadContactsMetres': [list(map(float, vertices[i])) for i in head_contacts],
            'glazingJoints': joint_checks}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
