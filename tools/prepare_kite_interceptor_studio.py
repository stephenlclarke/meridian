"""Generate the Hull Studio schema 1 definition from the qualified SH031 source."""
import argparse
import json
from pathlib import Path
import tomllib

from prepare_kite_interceptor_geometry import (
    ASSETS, DETAIL, PINS, authenticate, prepare, require,
)
from verify_kite_interceptor_geometry import INTEGRATION, verify
from hull_source_replay import clearance_probes, studio_definition


OUTPUT = INTEGRATION / 'KITE-INTERCEPTOR-STUDIO.json'
PROBE_RADIUS_METRES = .10


def definition():
    detail, native = authenticate(ASSETS)
    derived = prepare(ASSETS)
    geometry = json.loads(derived['SOURCE-GEOMETRY.json'])
    rounding = json.loads(derived['PIECES.json'])['roundingMetres']
    groups = derived['source-piece-membership.bin']
    fit = verify()['clearanceMillimetres']
    routes = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())['routes']
    probes = clearance_probes(routes, fit, PROBE_RADIUS_METRES)

    def mesh(original, membership):
        return {'vertices': original['vertices'], 'triangles': original['faces'],
                'groups': list(membership)}

    return studio_definition(geometry, rounding, mesh(detail, groups[:DETAIL[0]]),
                             mesh(native, groups[DETAIL[0]:]), detail,
                             tomllib.loads((ASSETS / 'resource.toml').read_text())['game']['speed'],
                             probes, PINS, (ASSETS / 'LICENSE').read_text())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=OUTPUT)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    data = (json.dumps(definition(), allow_nan=False, separators=(',', ':')) + '\n').encode()
    if args.check:
        require(args.output.read_bytes() == data, 'changed Kite Interceptor Hull Studio definition')
    else:
        args.output.write_bytes(data)


if __name__ == '__main__':
    main()
