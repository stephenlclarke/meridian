"""Replay exact SH018 openings, hatch, cockpit and original SH028 contact controls."""
from fractions import Fraction
import json
from pathlib import Path
import struct
import tomllib

from hull_contact_geometry import inside_y, projected_weights, require
from hull_contact_replay import open_routes, pinned_inputs, station_controls, support_cloud
from prepare_onager_geometry import DETAIL, NATIVE, PIECE_COUNT


ROOT = Path(__file__).resolve().parents[1]
INTEGRATION = ROOT / 'integration/sh018-onager'
FOLDER = 'assets/fleet/sh018/'
POINTS = FOLDER + 'source.vertices'
MEMBERSHIP = FOLDER + 'source-piece-membership.bin'
FACES = FOLDER + 'source-triangles.bin'
RESOURCE = FOLDER + 'resource.toml'
STATION = 'assets/legacy/sh028.physics'


def hatch_witness(faces, point, piece, spec):
    expected_plane = Fraction(13, 2)
    require(spec['faceIndices'] == [6, 7], 'wrong original C03 face indices')
    original_pair = [faces[i] for i in spec['faceIndices']]
    native_pair = [faces[DETAIL[1] + i] for i in spec['faceIndices']]
    require(native_pair == original_pair, 'original hatch pair differs between meshes')
    require(all(v[0] == expected_plane for tri in original_pair for v in tri),
            'changed original hatch plane')
    require(max(p[0] for p in piece) == expected_plane, 'chassis shifted the original hatch support')
    x, y, z = point
    gap = x - expected_plane
    require(0 < gap < Fraction(1, 50), 'hatch inner control leaves the rounded surface')
    weights = [projected_weights([p[1:] for p in tri], y, z) for tri in original_pair]
    require(any(w is not None and min(w) > 0 for w in weights), 'hatch control misses source interior')
    return {'originalFaceIndices': spec['faceIndices'], 'planeXMetres': float(expected_plane),
            'nominalRoundedStandOffMillimetres': 20, 'innerControlGapMillimetres': float(gap * 1000)}


def verify():
    data = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())
    frozen = pinned_inputs(ROOT, (POINTS, MEMBERSHIP, FACES, RESOURCE, STATION), data)
    vertices, pieces = support_cloud(frozen[POINTS], frozen[MEMBERSHIP], DETAIL[0] + NATIVE[0], PIECE_COUNT)
    clearances, _ = open_routes(data['routes'], pieces)
    require(len(clearances) == 6 and min(clearances.values()) >= 4, 'a SH018 opening closes')
    aligned, before, crossing = station_controls(frozen[STATION], data['station'], pieces, vertices)

    original = tomllib.loads(frozen[RESOURCE].decode())
    detail, native = original['design'], original['nativeDesign']
    materials = detail['faceMaterials'] + native['faceMaterials']
    faces = [[vertices[i] for i in f] for f in struct.iter_unpack('<3I', frozen[FACES])]
    joint = data['cockpitJoint']
    point = tuple(map(Fraction, joint['pointMetres']))
    counts = []
    for i, limits in enumerate(joint['faceRanges']):
        model = detail if i < 2 else native
        span = slice(*limits)
        ids = set(materials[span])
        if i % 2 == 0:
            require(ids <= {0, 2, 3} and all(model['materials'][m]['colour'] & 255 == 255 for m in ids),
                    'wrong original opaque cabin body')
        else:
            require(ids == {5} and model['materials'][5]['name'] == 'glazing', 'wrong original glazing')
        counts.append(inside_y(point, faces[span]))
    hatch = data['hatch']
    hatch_result = hatch_witness(faces, tuple(map(Fraction, hatch['innerProbeMetres'])),
                                 pieces[hatch['ownerPiece']], hatch)
    return {'clearanceMillimetres': clearances, 'alignedMillimetres': aligned,
            'offsetStartMillimetres': before, 'sourceLipWitness': crossing,
            'sourcePodContactsMetres': [list(map(float, vertices[i])) for i in data['sourcePodContacts']],
            'cockpitJoint': {'pointMetres': joint['pointMetres'], 'sourceFaceHitCountsAboveBelow': counts},
            'hatch': hatch_result}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
