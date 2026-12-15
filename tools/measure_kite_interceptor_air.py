"""Replay the measured SH031 fit and direct original-to-original difference."""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import trimesh

from hull_fit_replay import measured_original_difference, measured_surface
from prepare_kite_interceptor_geometry import DETAIL, NATIVE, PIECE_COUNT, require


ASSETS = Path(__file__).resolve().parents[1] / 'assets/fleet/sh031'


def load():
    manifest = json.loads((ASSETS / 'SOURCE-GEOMETRY.json').read_bytes())

    def read(name):
        data = (ASSETS / name).read_bytes()
        pin = manifest['outputs'][name]
        require(len(data) == pin['bytes'] and hashlib.sha256(data).hexdigest() == pin['sha256'],
                'changed SH031 audit input: ' + name)
        return data

    vertices = np.frombuffer(read('source.vertices'), dtype='<f8', offset=16).reshape(-1, 3)
    faces = np.frombuffer(read('source-triangles.bin'), dtype='<u4').reshape(-1, 3)
    membership = np.frombuffer(read('source-piece-membership.bin'), dtype='u1')
    names = json.loads(read('PIECES.json'))['pieces']
    require(len(names) == PIECE_COUNT and len(membership) == len(vertices)
            and set(membership) == set(range(PIECE_COUNT)), 'wrong SH031 audit support stream')
    groups = [np.flatnonzero(membership == slot) for slot in range(PIECE_COUNT)]
    points, tris = DETAIL[:2]
    meshes = {
        'detailed': (0, trimesh.Trimesh(vertices[:points], faces[:tris], process=False)),
        'native': (points, trimesh.Trimesh(vertices[points:], faces[tris:] - points, process=False)),
    }
    return vertices, names, groups, meshes


def audit():
    vertices, names, groups, meshes = load()
    return measured_surface(vertices, names, groups, meshes, {'detailed': 225, 'native': 1435}, 'SH031')


def original_difference():
    vertices, _, _, meshes = load()
    return measured_original_difference(vertices, meshes,
                                        [('detailed', range(DETAIL[0], DETAIL[0] + NATIVE[0])),
                                         ('native', range(DETAIL[0]))])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--difference', action='store_true')
    args = parser.parse_args()
    print(json.dumps(original_difference() if args.difference else audit(), indent=2))


if __name__ == '__main__':
    main()
