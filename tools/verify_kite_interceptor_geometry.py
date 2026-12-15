"""Replay exact SH031 hull openings, source joints and original SH028 station controls."""
import json
from pathlib import Path

from prepare_kite_interceptor_geometry import DETAIL, NATIVE, PIECE_COUNT, require

from hull_contact_geometry import inside_y, lip_intersection, separating_planes
from hull_contact_replay import joint_controls, open_routes, pinned_inputs, station_controls, support_cloud

ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh031-kite-interceptor'
FOLDER = 'assets/fleet/sh031/'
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
    require(len(clearances) == 6 and min(clearances.values()) >= 300, 'a SH031 swept channel closes')

    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)
    joints = joint_controls(frozen[RESOURCE], frozen[FACES], vertices, data['originalJoints'])
    require(len(joints) == 5, 'missing original blade or cockpit overlap')
    solid = data['sourceSolidContacts']
    require(len(solid) == 3 and len({frozen[MEMBERSHIP][i] for i in solid}) == 3,
            'missing a solid original hull control')
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceSolidContactsMetres': [list(map(float, vertices[i])) for i in solid],
            'originalJoints': joints}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
