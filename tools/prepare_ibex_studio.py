"""Generate the Hull Studio schema 1 definition from the qualified SH027 source."""
import json
import math

from hull_studio_output import run_definition_cli
from hull_studio_schema import bare_hull_definition
from prepare_ibex_geometry import (
    ASSETS, DETAIL, PINS, ROOT, authenticate, prepare, require,
)
from verify_ibex_geometry import INTEGRATION, verify


OUTPUT = INTEGRATION / 'IBEX-STUDIO.json'
PROBE_RADIUS_METRES = .10


def definition():
    detail, native = authenticate(ASSETS)
    prepared = prepare(ASSETS)
    require(detail['materials'] == native['materials'], 'Original Ibex palettes differ')
    fit = verify()['clearanceMillimetres']
    routes = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())['routes']
    probes = []
    for route in routes:
        name = route['name']
        require(fit[name] > PROBE_RADIUS_METRES * 1000, 'no source clearance for ' + name)
        start = [math.fsum(axis) / 3 for axis in zip(*route['triangle'], strict=True)]
        end = [a - b for a, b in zip(start, route['travel'], strict=True)]
        probes.append({'name': name, 'start': start, 'end': end, 'radiusMetres': PROBE_RADIUS_METRES})

    return bare_hull_definition(
        detail, native, prepared, detail_count=DETAIL[0], assets=ASSETS,
        source_hashes=PINS, clearances=probes,
    )


def main(argv=None):
    run_definition_cli(__doc__, OUTPUT, ROOT, definition, argv)


if __name__ == '__main__':
    main()
