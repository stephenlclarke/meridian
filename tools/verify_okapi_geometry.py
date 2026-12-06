"""Replay exact SH029 pallet, rail, cockpit and original SH028 contact controls."""
from fractions import Fraction
import json
from pathlib import Path
import struct
import tomllib

from hull_contact_geometry import inside_y, lip_intersection, separating_planes
from hull_contact_replay import open_routes, pinned_inputs, station_controls, support_cloud
from prepare_okapi_geometry import DETAIL, NATIVE, PIECE_COUNT, require


ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh029-okapi'
FOLDER = 'assets/fleet/sh029/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def pallet_rail_gap(faces, face_materials, ranges):
    lower, upper = (slice(*span) for span in ranges)
    require(set(face_materials[lower]) == {0} and set(face_materials[upper]) == {2},
            'changed original pallet or rail material')
    top = max(v[1] for tri in faces[lower] for v in tri)
    underside = min(v[1] for tri in faces[upper] for v in tri)
    gap = underside - top
    require(Fraction(99, 1000) <= gap <= Fraction(101, 1000), 'changed source top-rail spacing')
    return float(gap)


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = pinned_inputs(ROOT, (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION), data)
    vertices, pieces = support_cloud(frozen[POINTS], frozen[MEMBERSHIP], DETAIL[0] + NATIVE[0], PIECE_COUNT)
    clearances, _ = open_routes(data['routes'], pieces)
    require(len(clearances) == 7 and min(clearances.values()) >= 28, 'a SH029 swept channel closes')

    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)

    original = tomllib.loads(frozen[RESOURCE].decode())
    detail, native = original['design'], original['nativeDesign']
    face_materials = detail['faceMaterials'] + native['faceMaterials']
    faces = [[vertices[i] for i in f] for f in struct.iter_unpack('<3I', frozen[FACES])]
    require(all(model['materials'][m]['colour'] & 255 == 255 for model in (detail, native)
                for m in (0, 1, 2)), 'structural joint must use original opaque materials')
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
    require(len(joints) == 5, 'missing original pallet or cockpit overlap')
    rail_gaps = [pallet_rail_gap(faces, face_materials, ranges) for ranges in data['palletAndRailRanges']]
    solid = data['sourceRailContacts']
    require(len(solid) == 3 and len({frozen[MEMBERSHIP][i] for i in solid}) == 3,
            'missing a solid original rail control')
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceRailContactsMetres': [list(map(float, vertices[i])) for i in solid],
            'originalJoints': joints, 'originalTopRailGapsMetres': rail_gaps}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
