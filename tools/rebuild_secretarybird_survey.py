"""Rebuild the Secretarybird Survey inspection mesh from its pinned source selections."""
import json

import numpy as np
import trimesh

from hull_section_rebuild import rebuilt_section
from measure_banteng_geometry import solid
from prepare_secretarybird_survey import ORIGINAL, SCALE, load_source, require
from verify_secretarybird_survey import section


def rebuild_well(source, ids):
    vertices, original_faces, materials, mappings = source
    chosen = [vertices[index] for index in ids]
    faces = [[0, 1, 4], [1, 2, 4], [2, 0, 4], [0, 3, 1], [1, 3, 2], [2, 3, 0]]
    points = np.asarray(chosen) * float(SCALE)
    mesh = trimesh.Trimesh(points, faces, process=False)
    if mesh.volume < 0:
        faces = [list(reversed(face)) for face in faces]
        mesh = trimesh.Trimesh(points, faces, process=False)
    solid(mesh)
    uv = {}
    for face, mapping in zip(original_faces, mappings, strict=True):
        for source_vertex, source_uv in zip(face, mapping["uv"], strict=True):
            uv.setdefault(source_vertex, source_uv)
    indexed = [
        {"texture": mappings[16 if face_index < 3 else 0]["texture"], "uv": [uv[ids[vertex]] for vertex in face]}
        for face_index, face in enumerate(faces)
    ]
    return chosen, faces, [materials[16]]*3+[materials[0]]*3, indexed


def main():
    _, _, _, (_, original, _), (_, parts, _) = load_source()
    stored = (ORIGINAL / "GENERATED-COLLISION.json").read_bytes()
    candidate = json.loads(stored)
    wells = candidate["recessedWellSelections"]
    lofts = candidate["selectedSourceVertexIndices"]
    model = original | {name: [] for name in ("vertices", "faces", "faceMaterials", "faceTextures")}
    bindings = []
    for part in parts:
        index = str(part["index"])
        source = section(original, part)
        if index in wells:
            source = rebuild_well(source, wells[index])
        elif index in lofts:
            source = rebuilt_section(source, lofts[index])
        vertices, faces, materials, mappings = source
        start = len(model["vertices"])
        bindings.append({key: part[key] for key in ("index", "name", "creatorMethod")} | {
            "vertexStart": start, "vertexCount": len(vertices),
            "faceStart": len(model["faces"]), "faceCount": len(faces),
        })
        model["vertices"].extend(vertices)
        model["faces"].extend([[corner + start for corner in face] for face in faces])
        model["faceMaterials"].extend(materials)
        model["faceTextures"].extend(mappings)
    rebuilt = candidate | {"nativeCandidate": model, "parts": bindings}
    output = (json.dumps(rebuilt, separators=(",", ":")) + "\n").encode()
    require(output == stored, "Secretarybird Survey candidate differs after source reconstruction")


if __name__ == "__main__":
    main()
