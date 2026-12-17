"""Authenticate both original SH020 meshes and package the controlled source shield."""
import argparse
from fractions import Fraction
import json
from pathlib import Path
import struct

import archived_hull_geometry as archive
from encode_goshawk_visual import TEXTURES, encode_model
from hull_contact_geometry import require
from import_goshawk_envelope_source import components, pin


ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / 'assets/fleet/sh020'
DETAIL = (2064, 3472, 164)
NATIVE = (528, 952, 26)
PIECE_COUNT = 68
MAGIC = b'MSH020V1'
VISUAL_MAGIC = b'CROWVIZ1'
SCALE = Fraction(20000, 2533)
PINS = {
    'resource.toml': 'be4983ac1ac1d194e77cb67c8f83d51f9bfbbaa125e844733ec355455d6dec69',
    'native-export.json': 'c260bc59bef8e46dddf81056070a5b58712ad07255a57ed3f2f51ce3b4d29e9b',
    'engineering.json': 'f2c3b08d17db3f1fba450c93f699e6c81bdc32acd12e78d870b5fcd01c6f2711',
    'contract.toml': 'a4578fb4a6fc9bddd3bbda55fe802ed80e153c0389610e21bf98c5e5521062c5',
    'LICENSE': '033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766',
}
NATIVE_DETAIL = {
    0: 0, 5: 51, 10: 102, 11: 103, 12: 104, 13: 105, 18: 156, 19: 157,
    20: 158, 21: 159, 22: 160, 23: 161, 24: 162, 25: 163,
}


def document(data):
    return (json.dumps(data, indent=2, allow_nan=False) + '\n').encode()


def partition(detail, native, engineering):
    details, natives = components(detail), components(native)
    require((len(details), len(natives)) == (DETAIL[2], NATIVE[2]), 'changed source connectivity')
    names = []
    points = []
    by_name = {}
    primary = {}
    stock = engineering['stockComponents']
    require(len(stock) == len(details), 'missing detailed engineering component records')
    next_face = 0
    for index, (ids, record) in enumerate(zip(details, stock, strict=True)):
        start, count = record['faceStart'], record['faceCount']
        require(record['index'] == index and start == next_face and
                set(ids) == {i for face in detail['faces'][start:start + count] for i in face},
                'engineering component face range changed')
        next_face += count
        name = record['name']
        if '/recess-service-strut-' in name:
            parent = name.rsplit('/', 1)[0]
            points[by_name[parent]].extend(ids)
        else:
            by_name[name] = primary[index] = len(points)
            names.append(f'{index}:{name}')
            points.append(ids.copy())
    require(next_face == DETAIL[1], 'engineering components left source faces unbound')
    for index, ids in enumerate(natives):
        if index in NATIVE_DETAIL:
            equivalent = NATIVE_DETAIL[index]
            d = {tuple(detail['vertices'][i]) for i in details[equivalent]}
            require(all(tuple(native['vertices'][i]) in d for i in ids), 'native coarse source changed')
            slot = primary[equivalent]
        else:
            slot = len(points)
            names.append(f'native-service-well-{index}')
            points.append([])
        points[slot].extend(i + DETAIL[0] for i in ids)
    require(len(points) == PIECE_COUNT, 'wrong support count')
    return names, [sorted(ids) for ids in points]


def membership(faces, groups, length):
    slots = [None] * length
    for slot, ids in enumerate(groups):
        for i in ids:
            require(slots[i] is None, 'duplicate vertex assignment')
            slots[i] = slot
    require(None not in slots, 'source vertex missing from local supports')
    require(all(slots[a] == slots[b] == slots[c] for a, b, c in faces),
            'a source triangle crosses a support')
    return bytes(slots)


def prepare(folder):
    detail, native, engineering = archive.authenticate(
        folder, PINS, hull='SH020', name='Crow Prototype', scale=SCALE, length=30.0,
    )
    detail, native, spans = archive.calibrate(
        detail, native, DETAIL, NATIVE, palette='navy-copper', scale=SCALE, length=30.0,
    )
    names, groups = partition(detail, native, engineering)
    shifted = [[i + DETAIL[0] for i in f] for f in native['faces']]
    owners = membership(detail['faces'] + shifted, groups, DETAIL[0] + NATIVE[0])
    d_points, d_faces = archive.pack_model(detail, DETAIL, MAGIC, extra=NATIVE[0])
    n_points, n_faces = archive.pack_model(native, NATIVE, MAGIC)
    output = {
        'source.vertices': d_points + n_points[16:],
        'source-triangles.bin': d_faces + b''.join(struct.pack('<3I', *f) for f in shifted),
        'source-piece-membership.bin': owners,
        'PIECES.json': document({'pieces': names, 'roundingMetres': .02}),
        'visual.bin': encode_model(detail, d_points, d_faces, MAGIC, (DETAIL[0], NATIVE[0], DETAIL[1]), VISUAL_MAGIC),
        'native-visual.bin': encode_model(native, n_points, n_faces, MAGIC, (NATIVE[0], 0, NATIVE[1]), VISUAL_MAGIC),
    }
    output['SOURCE-GEOMETRY.json'] = document({
        'id': 'SH020', 'name': 'Crow Prototype', 'legacyRevision': 'a11fe16924d87d06021816f9037952afcbac08db',
        'metresPerSourceUnit': str(SCALE), 'sourceOriginUnchanged': True,
        'detail': dict(zip(('vertices', 'faces', 'components'), DETAIL, strict=True), bounds=spans[:2]),
        'native': dict(zip(('vertices', 'faces', 'components'), NATIVE, strict=True), bounds=spans[2:],
                       faceLimit=512, faceLimitStatus='ORIGINAL_EXCEEDS_LIMIT'),
        'shapePieces': PIECE_COUNT, 'membershipEncoding': 'one u8 support index per source vertex',
        'textures': TEXTURES, 'pins': PINS, 'outputs': {name: pin(raw) for name, raw in output.items()},
    })
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--assets', type=Path, default=FOLDER)
    parser.add_argument('--check', action='store_true')
    config = parser.parse_args()
    for name, data in prepare(config.assets).items():
        path = config.assets / name
        if config.check:
            require(path.read_bytes() == data, 'changed SH020 encoding: ' + name)
        else:
            path.write_bytes(data)


if __name__ == '__main__':
    main()
