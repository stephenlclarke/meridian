"""Generate the Hull Studio schema 1 definition from the qualified SH026 source."""
import json
import math

from hull_studio_output import run_definition_cli
from hull_studio_schema import bare_hull_definition
from prepare_harrier_geometry import (
    ASSETS, DETAIL, PINS, ROOT, authenticate, prepare, require,
)
from verify_harrier_geometry import INTEGRATION, verify


OUTPUT = INTEGRATION / 'HARRIER-STUDIO.json'
POD_RADIUS_METRES = .10
RAIL_RADIUS_METRES = .05


def definition():
    detail, native = authenticate(ASSETS)
    prepared = prepare(ASSETS)
    require(detail['materials'] == native['materials'], 'Original Harrier palettes differ')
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

    return bare_hull_definition(
        detail, native, prepared, detail_count=DETAIL[0], assets=ASSETS,
        source_hashes=PINS, clearances=probes, substitute_untextured_uv=True,
    )


def main(argv=None):
    run_definition_cli(__doc__, OUTPUT, ROOT, definition, argv)


if __name__ == '__main__':
    main()
