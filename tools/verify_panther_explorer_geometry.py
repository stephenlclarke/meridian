"""Replay exact SH032 hull openings, source joints and original SH028 station controls."""
from fractions import Fraction
import json
from pathlib import Path

from prepare_panther_explorer_geometry import NATIVE, PIECE_COUNT, SUPPORT_VERTICES, require
from hull_contact_geometry import inside_y, lip_intersection, projected_weights, separating_planes

from hull_contact_replay import joint_controls, open_routes, pinned_inputs, station_controls, support_cloud

ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh032-panther-explorer'
FOLDER = 'assets/fleet/sh032/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def blocked_merged_arch(points, triangle, travel):
    require(len(points) in (2, 4) and len(set(points)) == len(points), 'expected distinct original arch vertices')
    require(travel[0] == travel[1] == 0 and travel[2] != 0
            and len({p[2] for p in triangle}) == 1, 'expected longitudinal triangle sweep')
    point = tuple(sum(axis) / len(points) for axis in zip(*points, strict=True))
    x, y, z = point
    weights = projected_weights([p[:2] for p in triangle], x, y)
    low, high = sorted((triangle[0][2], triangle[0][2] - travel[2]))
    require(weights is not None and min(weights) > 0 and low < z < high,
            'merged-arch witness lies outside the swept triangle')
    return [float(coordinate) for coordinate in point]


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = pinned_inputs(ROOT, (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION), data)
    vertices, pieces = support_cloud(frozen[POINTS], frozen[MEMBERSHIP], sum(SUPPORT_VERTICES), PIECE_COUNT)
    clearances, sweeps = open_routes(data['routes'], pieces)
    require(len(clearances) == 14 and min(clearances.values()) >= 200, 'a SH032 swept channel closes')
    blocked = {}
    for arch in data['mergedArches']:
        route = arch['route']
        ids = arch['nativeVertices']
        require(all(type(i) is int and 0 <= i < NATIVE[0] for i in ids), 'wrong original native arch vertex')
        start = SUPPORT_VERTICES[0]
        original = [vertices[start + i] for i in ids]
        slots = arch['supportSlots']
        require(len(slots) in (2, 4) and slots == list(range(slots[0], slots[-1] + 1)),
                'arch merge must join successive supports')
        merged = {point for slot in slots for point in pieces[slot]}
        require(all(point in merged for point in original), 'merged supports omit an original witness vertex')
        blocked[route] = blocked_merged_arch(original, *sweeps[route])
    expected = {f'{side}-{part}' for side in ('left', 'right')
                for part in ('under-arch-channel', 'fore-arch-shoulder', 'mid-arch-shoulder', 'aft-arch-shoulder')}
    require(set(blocked) == expected, 'missing paired merged arch controls')

    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)
    joints = joint_controls(frozen[RESOURCE], frozen[FACES], vertices, data['originalJoints'])
    require(len(joints) == 10, 'missing original pressure hull, sponson or drive joint')
    solid = data['sourceSolidContacts']
    require(len(solid) == 4 and len({frozen[MEMBERSHIP][i] for i in solid}) == 4,
            'missing a solid original hull control')
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourceSolidContactsMetres': [list(map(float, vertices[i])) for i in solid],
            'originalJoints': joints, 'mergedArchBlockedPointsMetres': blocked}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
