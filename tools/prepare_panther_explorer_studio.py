"""Generate the Hull Studio schema 1 definition from the qualified SH032 source."""
import argparse
import json
from pathlib import Path
import struct
import tomllib

from prepare_panther_explorer_geometry import (
    ASSETS, DETAIL, PINS, ROOT, SUPPORT_VERTICES, authenticate, prepare, require,
)
from atomic_asset_output import checked_directory, checked_file, replace_output, temporary_path
from hull_source_replay import clearance_probes, studio_definition
from verify_panther_explorer_geometry import INTEGRATION, verify


OUTPUT = INTEGRATION / 'PANTHER-EXPLORER-STUDIO.json'
PROBE_RADIUS_METRES = .10


def definition():
    detail, _ = authenticate(ASSETS)
    derived = prepare(ASSETS)
    geometry = json.loads(derived['SOURCE-GEOMETRY.json'])
    rounding = json.loads(derived['PIECES.json'])['roundingMetres']
    groups = derived['source-piece-membership.bin']
    fit = verify()['clearanceMillimetres']
    routes = json.loads((INTEGRATION / 'FIXTURES.json').read_bytes())['routes']
    probes = clearance_probes(routes, fit, PROBE_RADIUS_METRES)

    points = list(struct.iter_unpack('<3d', derived['source.vertices'][16:]))
    faces = list(struct.iter_unpack('<3I', derived['source-triangles.bin']))
    split = SUPPORT_VERTICES[0]

    def mesh(vertices, triangles, membership):
        return {'vertices': vertices, 'triangles': triangles, 'groups': list(membership)}

    return studio_definition(
        geometry, rounding, mesh(points[:split], faces[:DETAIL[1]], groups[:split]),
        mesh(points[split:], [[i - split for i in face] for face in faces[DETAIL[1]:]], groups[split:]),
        detail, tomllib.loads((ASSETS / 'resource.toml').read_text())['game']['speed'], probes, PINS,
        (ASSETS / 'LICENSE').read_text())


def checked_output(selected):
    require('..' not in selected.parts and selected.suffix == '.json', 'Invalid Panther Explorer Studio filename')
    path, scratch = temporary_path(selected.absolute())
    if path != OUTPUT:
        require(path.is_relative_to(scratch) and not path.is_relative_to(ROOT),
                'Choose the canonical Explorer file or a temporary JSON file')
    checked_directory(path.parent)
    return checked_file(path)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=OUTPUT,
                        help='canonical Explorer definition or a temporary JSON file')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args(argv)
    output = checked_output(args.output)
    if args.check:
        require(output.is_file(), 'Explorer check requires an existing definition')
    data = (json.dumps(definition(), allow_nan=False, separators=(',', ':')) + '\n').encode()
    if args.check:
        require(output.read_bytes() == data, 'changed Panther Explorer Hull Studio definition')
    else:
        replace_output(output, data)


if __name__ == '__main__':
    main()
