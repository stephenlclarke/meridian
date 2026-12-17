"""Prepare the original metre-authored SH018 collision and visual streams."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import tomllib

from encode_goshawk_visual import TEXTURES
from hull_source_replay import encode_visual, source_bounds
from import_goshawk_envelope_source import components, pin


ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / 'assets/fleet/sh018'
DETAIL = (1992, 3864, 30)
NATIVE = (140, 236, 11)
PIECE_COUNT = 26
MAGIC = b'MSH018V1'
VISUAL_MAGIC = b'ONAGVIZ1'
UNMAPPED = 0xffff_ffff
LEGACY = 'a11fe16924d87d06021816f9037952afcbac08db'
NATIVE_PATH = 'fleet-completion-20261019/batch-02-native-lod/SH018-design.toml'
SOURCE_SHA = '40e2a5fdd0f7945141cb55701deab76a64f974a38133f86333bb4fd8d199fbf6'
PINS = {
    'resource.toml': '7f58accbbe2b13deaeed84c6ad913801ac947d2ccf3e1a1189d9cde18222d63e',
    'native-export.json': '92280e976a8410894368ae0ca749640194932f1c8304a92450a6c0cb11118ec1',
    'contract.toml': '93ec89428324d31d6639ad069107c767d7c0129d1683d26f27475fc89a56cc38',
    'LICENSE': '033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766',
}
DETAIL_NAMES = (
    'central-chassis', 'opaque-cockpit-body', 'left-aft-pod', 'left-forward-pod',
    'left-underframe-rail', 'left-drive', 'left-drive', 'left-drive', 'right-aft-pod',
    'right-forward-pod', 'right-underframe-rail', 'right-drive', 'right-drive',
    'right-drive', 'glazing', 'canopy-crest',
    'left-pipe', 'left-pipe-mount', *(f'left-pipe-clamp-{i}' for i in range(5)),
    'right-pipe', 'right-pipe-mount', *(f'right-pipe-clamp-{i}' for i in range(5)),
)
NATIVE_DETAIL = (0, 1, 2, 3, 4, 5, 8, 9, 10, 11, 14)


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def document(data):
    return (json.dumps(data, indent=2, allow_nan=False) + '\n').encode()


def authenticate(folder):
    raw = {name: (folder / name).read_bytes() for name in PINS}
    for name, data in raw.items():
        require(hashlib.sha256(data).hexdigest() == PINS[name], 'changed SH018 original: ' + name)
    resource = tomllib.loads(raw['resource.toml'].decode())
    contract = tomllib.loads(raw['contract.toml'].decode())
    export = json.loads(raw['native-export.json'])
    require(resource['id'] == contract['id'] == export['id'] == 'SH018'
            and resource['name'] == contract['name'] == 'Onager', 'wrong original identity')
    require(export['sourcePath'] == contract['source']['geometryFile'] == NATIVE_PATH
            and export['sourceSHA256'] == contract['source']['geometrySHA256'] == SOURCE_SHA
            and export['coordinateUnits'] == 'metres', 'wrong approved Onager metre source')
    detail, native = resource['design'], resource['nativeDesign']
    require(native == export['nativeDesign'], 'resource native does not match approved archived mesh')
    require(NATIVE[1] <= contract['geometry']['nativeFaceLimit'] == 512, 'wrong native face limit')
    for mesh in (detail, native):
        require(mesh['faces'][6:8] == [[1, 2, 6], [1, 6, 5]], 'changed original C03 hatch faces')
        require([mesh['vertices'][i] for i in (1, 2, 6, 5)] ==
                [[6.5, -4.5, -12.5], [6.5, 2.5, -12.5], [6.5, 2.5, 12.5], [6.5, -4.5, 12.5]],
                'changed original C03 hatch plane')
    return detail, native


def owners(mesh, labels, counts, slots):
    groups = components(mesh)
    require(len(groups) == counts[2], 'wrong original component count')
    assigned = [None] * counts[0]
    for group, label in zip(groups, labels, strict=True):
        for index in group:
            assigned[index] = slots[label]
    require(all(assigned[a] == assigned[b] == assigned[c] for a, b, c in mesh['faces']),
            'source triangle crosses local supports')
    return bytes(assigned)


def prepare(folder):
    detail, native = authenticate(folder)
    detail_bounds = source_bounds(detail, DETAIL, 'ochre-steel')
    native_bounds = source_bounds(native, NATIVE, 'ochre-steel')
    require(detail_bounds == [[-10.2, -5.4, -16.59], [10.2, 8.16, 14.5]]
            and native_bounds == [[-10.2, -5.4, -16.59], [10.2, 8.06, 14.5]],
            'changed authored metre envelope')
    names = list(dict.fromkeys(DETAIL_NAMES))
    require(len(names) == PIECE_COUNT, 'wrong local support count')
    slots = {name: i for i, name in enumerate(names)}
    memberships = owners(detail, DETAIL_NAMES, DETAIL, slots)
    memberships += owners(native, [DETAIL_NAMES[i] for i in NATIVE_DETAIL], NATIVE, slots)
    points = detail['vertices'] + native['vertices']
    vertices = struct.pack('<8sII', MAGIC, DETAIL[0], NATIVE[0])
    vertices += b''.join(struct.pack('<3d', *point) for point in points)
    faces = detail['faces'] + [[i + DETAIL[0] for i in face] for face in native['faces']]
    output = {
        'source.vertices': vertices,
        'source-triangles.bin': b''.join(struct.pack('<3I', *face) for face in faces),
        'source-piece-membership.bin': memberships,
        'PIECES.json': document({'pieces': names, 'roundingMetres': .02}),
        'visual.bin': encode_visual(detail, VISUAL_MAGIC, 'invalid Onager visual face'),
        'native-visual.bin': encode_visual(native, VISUAL_MAGIC, 'invalid Onager visual face'),
    }
    output['SOURCE-GEOMETRY.json'] = document({
        'id': 'SH018', 'name': 'Onager', 'legacyRevision': LEGACY,
        'sourceUnits': 'metres', 'metresPerSourceUnit': 1,
        'detail': dict(zip(('vertices', 'faces', 'components'), DETAIL, strict=True), bounds=detail_bounds),
        'native': dict(zip(('vertices', 'faces', 'components'), NATIVE, strict=True), bounds=native_bounds,
                       faceLimit=512, approvedSourcePath=NATIVE_PATH, approvedSourceSha256=SOURCE_SHA),
        'hatch': {'faceIndices': [6, 7], 'outwardPlaneXMetres': 6.5},
        'shapePieces': PIECE_COUNT, 'textures': TEXTURES, 'unmappedMaterialSlot': UNMAPPED,
        'pins': PINS, 'outputs': {name: pin(data) for name, data in output.items()},
    })
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--assets', type=Path, default=ASSETS)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    for name, data in prepare(args.assets).items():
        out = args.assets / name
        if args.check:
            require(out.read_bytes() == data, 'changed SH018 encoding: ' + name)
        else:
            out.write_bytes(data)


if __name__ == '__main__':
    main()
