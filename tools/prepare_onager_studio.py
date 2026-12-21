"""Rebuild the Onager Studio package with its 26 qualified collision pieces."""
import argparse
import json
import tomllib

from atomic_asset_output import replace_output
from hull_source_replay import clearance_probes, studio_definition
from prepare_onager_geometry import ASSETS, PINS, authenticate, prepare, require
from verify_onager_geometry import INTEGRATION, verify

OUTPUT = INTEGRATION / 'ONAGER-STUDIO.json'


def definition():
    detail, native = authenticate(ASSETS)
    require(detail['materials'] == native['materials'], 'Onager palettes differ')
    derived = prepare(ASSETS)
    geometry = json.loads(derived['SOURCE-GEOMETRY.json'])
    rounding = json.loads(derived['PIECES.json'])['roundingMetres']
    groups = derived['source-piece-membership.bin']
    split = len(detail['vertices'])
    routes = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())['routes']
    distances = verify()['clearanceMillimetres']
    probes = []
    for route in routes:
        radius = .003 if route['name'] == 'hatch-outer-strip' else .1
        probes.extend(clearance_probes([route], distances, radius))

    def mesh(source, membership):
        return {'vertices': source['vertices'], 'triangles': source['faces'], 'groups': list(membership)}

    speed = tomllib.loads((ASSETS / 'resource.toml').read_text())['game']['speed']
    result = studio_definition(
        geometry, rounding, mesh(detail, groups[:split]), mesh(native, groups[split:]),
        detail, speed, probes, PINS, (ASSETS / 'LICENSE').read_text())
    result['nativeFaceMaterials'] = native['faceMaterials']
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args(argv)
    data = (json.dumps(definition(), separators=(',', ':'), allow_nan=False) + '\n').encode()
    if args.check:
        require(OUTPUT.read_bytes() == data, 'Changed Onager Studio package')
    else:
        replace_output(OUTPUT, data)


if __name__ == '__main__':
    main()
