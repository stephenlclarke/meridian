"""Replay exact SH020 fork openings, cockpit and original SH028 contact controls."""
from fractions import Fraction
import json
from pathlib import Path
import struct
import tomllib

from hull_contact_geometry import inside_y, require
from hull_contact_replay import open_routes, pinned_inputs, station_controls, support_cloud
from prepare_crow_prototype_geometry import DETAIL, NATIVE, PIECE_COUNT


ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh020-crow-prototype'
FOLDER = 'assets/fleet/sh020/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = pinned_inputs(ROOT, (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION), data)
    vertices, pieces = support_cloud(frozen[POINTS], frozen[MEMBERSHIP], DETAIL[0] + NATIVE[0], PIECE_COUNT)
    clearances, _ = open_routes(data['routes'], pieces)
    require(len(clearances) == 4 and min(clearances.values()) >= 1_000, 'a SH020 fork opening closes')
    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)

    original = tomllib.loads(frozen[RESOURCE].decode())
    detail, native = original['design'], original['nativeDesign']
    face_materials = detail['faceMaterials'] + native['faceMaterials']
    faces = [[vertices[i] for i in f] for f in struct.iter_unpack('<3I', frozen[FACES])]
    require(all(model['materials'][m]['colour'] & 255 == 255 for model in (detail, native)
                for m in (0, 2)), 'body and crossmember must be opaque')
    joints = []
    for joint in data['cockpitJoints']:
        point = tuple(map(Fraction, joint['pointMetres']))
        counts = []
        for limits, material in zip(joint['faceRanges'], joint['materials'], strict=True):
            span = slice(*limits)
            require(set(face_materials[span]) == {material}, 'changed source joint material')
            counts.append(inside_y(point, faces[span]))
        joints.append({'name': joint['name'], 'pointMetres': joint['pointMetres'],
                       'sourceFaceHitCountsAboveBelow': counts})
    arm_contacts = data['sourceArmContacts']
    require(len(arm_contacts) == 2 and len({frozen[MEMBERSHIP][i] for i in arm_contacts}) == 2,
            'arms have no separate original solid controls')
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceArmContactsMetres': [list(map(float, vertices[i])) for i in arm_contacts],
            'cockpitJoints': joints}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
