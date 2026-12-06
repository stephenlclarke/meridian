"""Shared reconstruction of source-bound metre hull definitions and visual streams."""
import math
import struct

from encode_goshawk_visual import TEXTURES
from hull_contact_geometry import require


def clearance_probes(routes, clearance, radius):
    result = []
    for route in routes:
        name = route['name']
        require(clearance[name] > radius * 1000, 'no source clearance for ' + name)
        start = [math.fsum(axis) / 3 for axis in zip(*route['triangle'], strict=True)]
        end = [a - b for a, b in zip(start, route['travel'], strict=True)]
        result.append(dict(name=name, start=start, end=end, radiusMetres=radius))
    return result


def studio_materials(model):
    return [dict(name=row['name'], rgb=[row['colour'] >> shift & 255 for shift in (24, 16, 8)],
                 alpha=row['colour'] & 255, emissive=row['emissive']) for row in model['materials']]


def studio_textures(model):
    maps = model['textures']
    return [dict(uv=row['uv'], texture=maps[row['texture']]['asset'] if row['texture'] >= 0 else None)
            for row in model['faceTextures']]


def studio_definition(geometry, rounding, detail, native, original, speed, probes, pins, license_text):
    """Build the common schema; caller provides authenticated source and remapped meshes."""
    return dict(schema=1, id=geometry['id'], name=geometry['name'],
                metresPerUnit=geometry['metresPerSourceUnit'], roundingMetres=rounding,
                detail=detail, native=native, materials=studio_materials(original),
                faceMaterials=original['faceMaterials'], faceTextures=studio_textures(original),
                engineering=None, flight={'maxSpeed': speed}, clearances=probes,
                provenance=dict(sourceId=geometry['id'], revision=geometry['legacyRevision'],
                                sourceHashes=pins, derivedHashes=geometry['outputs'], license=license_text,
                                originalMetresPerUnit=geometry['metresPerSourceUnit']))


def source_bounds(mesh, counts, palette):
    coords, faces = mesh['vertices'], mesh['faces']
    require((len(coords), len(faces)) == counts[:2], 'wrong original source counts')
    require(mesh['license'] == mesh['appearanceLicense'] == 'MIT'
            and mesh['paletteName'] == palette, 'wrong appearance provenance')
    maps = mesh['textures']
    require([item['asset'] for item in maps] == TEXTURES
            and all(t['repeat'] and t['license'] == 'MIT' for t in maps), 'wrong original shared maps')
    require(all(len(p) == 3 and all(map(math.isfinite, p)) for p in coords), 'invalid original coordinates')
    for face in faces:
        require(len(face) == len(set(face)) == 3 and all(type(i) is int and 0 <= i < len(coords) for i in face),
                'invalid original triangle')
    return [list(map(func, zip(*coords, strict=True))) for func in (min, max)]


def encode_visual(mesh, magic, invalid_face):
    faces = mesh['faces']
    buffer = bytearray(struct.pack('<8sII', magic, 3 * len(faces), 56))
    for face, material_id, mapping in zip(faces, mesh['faceMaterials'], mesh['faceTextures'], strict=True):
        a, b, c = points = [mesh['vertices'][i] for i in face]
        ab = [q - p for p, q in zip(a, b, strict=True)]
        ac = [q - p for p, q in zip(a, c, strict=True)]
        cross = [ab[j] * ac[k] - ab[k] * ac[j] for j, k in ((1, 2), (2, 0), (0, 1))]
        length = math.sqrt(sum(v * v for v in cross))
        slot = mapping['texture']
        require(length > 0 and math.isfinite(length) and -1 <= slot < len(TEXTURES), invalid_face)
        material = mesh['materials'][material_id]
        rgba = [(material['colour'] >> shift & 255) / 255 for shift in (24, 16, 8, 0)]
        normal = [v / length for v in cross]
        for point, uv in zip(points, mapping['uv'], strict=True):
            buffer.extend(struct.pack('<12fII', *point, *normal, *rgba, *uv, slot & 0xffffffff,
                                      int(material['emissive'])))
    return bytes(buffer)
