"""Authenticate and calibrate the archived Crow and Mole Miner mesh pairs."""
from fractions import Fraction
import hashlib
import json
import math
import struct
import tomllib

from encode_goshawk_visual import TEXTURES
from hull_contact_geometry import require


APPEARANCE = ('vertices', 'faces', 'faceMaterials', 'materials', 'faceTextures', 'textures')


def authenticate(folder, pins, *, hull, name, scale, length):
    raw = {path: (folder / path).read_bytes() for path in pins}
    for path, encoded in raw.items():
        require(hashlib.sha256(encoded).hexdigest() == pins[path], f"changed {hull} original: {path}")
    source = tomllib.loads(raw['resource.toml'].decode())
    archive = json.loads(raw['native-export.json'])
    engineering = json.loads(raw['engineering.json'])
    contract = tomllib.loads(raw['contract.toml'].decode())
    require(source['id'] == archive['id'] == engineering['id'] == contract['id'] == hull,
            'wrong original identity')
    require(source['name'] == contract['name'] == name, f"wrong {hull} name")
    require(engineering['contractSHA256'] == pins['contract.toml']
            and contract['source']['geometrySHA256'] == archive['sourceSHA256']
            == engineering['detailedSourceSHA256'], 'wrong original lineage')
    require(Fraction(engineering['metresPerSourceUnitExact']) == scale
            and engineering['metresPerSourceUnit'] == float(scale)
            and engineering['targetDetailedLengthMetres'] == length
            and engineering['sourceOriginUnchanged'], f"wrong {hull} calibration")
    require(contract['geometry']['nativeFaceLimit'] == 512 < len(archive['nativeDesign']['faces']),
            'changed native face discrepancy')
    detail, native = source['design'], source['nativeDesign']
    require(all(native[key] == archive['nativeDesign'][key] for key in APPEARANCE),
            'archived native mesh differs from the active original')
    return detail, native, engineering


def metric(source, counts, *, palette, scale):
    coords, faces = source['vertices'], source['faces']
    require((len(coords), len(faces)) == counts[:2], 'wrong source mesh dimensions')
    require(source['paletteName'] == palette and source['license'] == source['appearanceLicense'] == 'MIT',
            'wrong source appearance')
    require([item['asset'] for item in source['textures']] == TEXTURES, 'wrong source texture assets')
    require(all(len(p) == 3 and all(math.isfinite(v) for v in p) for p in coords),
            'invalid source coordinates')
    require(all(len(face) == len(set(face)) == 3 and
                all(type(i) is int and 0 <= i < len(coords) for i in face) for face in faces),
            'invalid original triangle')
    return {**source, 'vertices': [[value * float(scale) for value in point] for point in coords]}


def calibrate(detail, native, detail_counts, native_counts, *, palette, scale, length):
    detail = metric(detail, detail_counts, palette=palette, scale=scale)
    native = metric(native, native_counts, palette=palette, scale=scale)
    spans = [[take(axis) for axis in zip(*model['vertices'], strict=True)]
             for model in (detail, native) for take in (min, max)]
    require(all(math.isclose(spans[i + 1][2] - spans[i][2], length, rel_tol=0, abs_tol=1e-12)
                for i in (0, 2)), 'wrong metric hull length')
    return detail, native, spans


def pack_model(model, counts, magic, extra=0):
    header = struct.pack('<8sII', magic, counts[0], extra)
    vertices = header + b''.join(struct.pack('<3d', *point) for point in model['vertices'])
    triangles = b''.join(struct.pack('<3I', *face) for face in model['faces'])
    return vertices, triangles
