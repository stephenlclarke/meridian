"""Generate the Hull Studio schema 1 definition from the qualified SH026 source."""
import argparse
import json
import math
from pathlib import Path
import tomllib

from atomic_asset_output import replace_output
from hull_studio_output import studio_definition_path
from prepare_harrier_geometry import (
    ASSETS, DETAIL, PINS, ROOT, authenticate, prepare, require,
)
from verify_harrier_geometry import INTEGRATION, verify


OUTPUT = INTEGRATION / 'HARRIER-STUDIO.json'
POD_RADIUS_METRES = .10
RAIL_RADIUS_METRES = .05


def definition():
    detail, native = authenticate(ASSETS)
    derived = prepare(ASSETS)
    geometry = json.loads(derived['SOURCE-GEOMETRY.json'])
    rounding = json.loads(derived['PIECES.json'])['roundingMetres']
    require(detail['materials'] == native['materials'], 'Original Harrier palettes differ')
    groups = derived['source-piece-membership.bin']
    fit = verify()['clearanceMillimetres']
    routes = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())['routes']
    probes = []
    for route in routes:
        name = route['name']
        radius = RAIL_RADIUS_METRES if name.endswith('-empty-rail') else POD_RADIUS_METRES
        require(fit[name] > radius * 1000, 'no source clearance for ' + name)
        start = [math.fsum(axis) / 3 for axis in zip(*route['triangle'], strict=True)]
        end = [a - b for a, b in zip(start, route['travel'], strict=True)]
        probes.append({'name': name, 'start': start, 'end': end, 'radiusMetres': radius})

    def mesh(original, membership):
        return {'vertices': original['vertices'], 'triangles': original['faces'],
                'groups': list(membership)}

    return {
        'schema': 1,
        'id': geometry['id'],
        'name': geometry['name'],
        'metresPerUnit': geometry['metresPerSourceUnit'],
        'roundingMetres': rounding,
        'detail': mesh(detail, groups[:DETAIL[0]]),
        'native': mesh(native, groups[DETAIL[0]:]),
        'materials': [
            {'name': row['name'], 'rgb': [row['colour'] >> shift & 255 for shift in (24, 16, 8)],
             'alpha': row['colour'] & 255, 'emissive': row['emissive']}
            for row in detail['materials']
        ],
        'faceMaterials': detail['faceMaterials'],
        'nativeFaceMaterials': native['faceMaterials'],
        'faceTextures': [
            {'uv': row['uv'] if row['texture'] >= 0 else [[0.0, 0.0]] * 3, 'texture': detail['textures'][row['texture']]['asset']
             if row['texture'] >= 0 else None}
            for row in detail['faceTextures']
        ],
        'engineering': None,
        'flight': {'maxSpeed': tomllib.loads((ASSETS / 'resource.toml').read_text())['game']['speed']},
        'clearances': probes,
        'provenance': {
            'sourceId': geometry['id'],
            'revision': geometry['legacyRevision'],
            'sourceHashes': PINS,
            'derivedHashes': geometry['outputs'],
            'license': (ASSETS / 'LICENSE').read_text(),
            'originalMetresPerUnit': geometry['metresPerSourceUnit'],
        },
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=OUTPUT,
                        help='canonical definition or a temporary JSON file')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args(argv)
    output = studio_definition_path(args.output, OUTPUT, ROOT)
    if args.check:
        require(output.is_file(), "Studio check requires an existing definition")
    data = (json.dumps(definition(), allow_nan=False, separators=(',', ':')) + '\n').encode()
    if args.check:
        require(output.read_bytes() == data, 'changed Harrier Hull Studio definition')
    else:
        replace_output(output, data)


if __name__ == '__main__':
    main()
