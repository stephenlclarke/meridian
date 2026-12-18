"""Serialize a bare original hull and its source evidence for Hull Studio."""
import json
import tomllib


def studio_mesh(mesh, groups):
    return {
        'vertices': mesh['vertices'],
        'triangles': mesh['faces'],
        'groups': list(groups),
    }


def studio_material(material):
    colour = material['colour']
    return {
        'name': material['name'],
        'rgb': [colour >> shift & 255 for shift in (24, 16, 8)],
        'alpha': colour & 255,
        'emissive': material['emissive'],
    }


def studio_textures(detail, substitute_untextured_uv):
    faces = []
    for face in detail['faceTextures']:
        texture = face['texture']
        uv = face['uv']
        if texture < 0 and substitute_untextured_uv:
            uv = [[0.0, 0.0]] * 3
        faces.append({
            'uv': uv,
            'texture': detail['textures'][texture]['asset'] if texture >= 0 else None,
        })
    return faces


def bare_hull_definition(detail, native, prepared, *, detail_count, assets,
                         source_hashes, clearances, substitute_untextured_uv=False):
    """Package two authenticated meshes, retaining the original key and face order."""
    geometry = json.loads(prepared['SOURCE-GEOMETRY.json'])
    groups = prepared['source-piece-membership.bin']
    rounding = json.loads(prepared['PIECES.json'])['roundingMetres']
    speed = tomllib.loads((assets / 'resource.toml').read_text())['game']['speed']
    provenance = {
        'sourceId': geometry['id'],
        'revision': geometry['legacyRevision'],
        'sourceHashes': source_hashes,
        'derivedHashes': geometry['outputs'],
        'license': (assets / 'LICENSE').read_text(),
        'originalMetresPerUnit': geometry['metresPerSourceUnit'],
    }
    return {
        'schema': 1,
        'id': geometry['id'],
        'name': geometry['name'],
        'metresPerUnit': geometry['metresPerSourceUnit'],
        'roundingMetres': rounding,
        'detail': studio_mesh(detail, groups[:detail_count]),
        'native': studio_mesh(native, groups[detail_count:]),
        'materials': [studio_material(material) for material in detail['materials']],
        'faceMaterials': detail['faceMaterials'],
        'nativeFaceMaterials': native['faceMaterials'],
        'faceTextures': studio_textures(detail, substitute_untextured_uv),
        'engineering': None,
        'flight': {'maxSpeed': speed},
        'clearances': clearances,
        'provenance': provenance,
    }
