"""Measure the separate SH052 project candidate and both original references."""

import argparse
from collections import Counter
from collections.abc import Callable
from dataclasses import dataclass
import json
from math import isqrt
import sys
import tomllib

import numpy as np
import trimesh

from banteng_art_mesh import SCALE, assemble
from measure_goshawk_surface_fit import GRID
from measure_lanner_geometry import load_reference_records, validated_reference_fan
from prepare_banteng_geometry import INTEGRATION, ORIGINAL, build
from vulture_mk_i_exact_fit import full_upper, grid_index


REFERENCE_FANS_SHA = "7c6f7a1c939a55aae2afa6d0b45afed830265f9bf0e757d9cfab0801180c97f5"
REFERENCE_DIAGNOSTIC_SHA = "39b4ae6ee60347289f5556c39a7359a01ab34de4ff3b341e3f0b09a1e4867b84"


def section(model, part):
    start = part["vertexStart"]
    span = slice(part["faceStart"], part["faceStart"] + part["faceCount"])
    return (
        model["vertices"][start:start + part["vertexCount"]],
        [[i - start for i in row] for row in model["faces"][span]],
        model["faceMaterials"][span],
        model["faceTextures"][span],
    )


def solid(mesh):
    used = set(mesh.faces.flatten().tolist())
    edges = Counter((a, b) for a, b, c in mesh.faces.tolist() for a, b in ((a, b), (b, c), (c, a)))
    if used != set(range(len(mesh.vertices))) or not all(
        count == edges[(b, a)] == 1 for (a, b), count in edges.items()
    ):
        raise ValueError("Banteng part has invalid or open topology")
    if len(mesh.vertices) - len(edges) // 2 + len(mesh.faces) != 2:
        raise ValueError("Banteng part has a through-hole in its source topology")
    if mesh.volume <= 0 or not np.all(mesh.area_faces > 0):
        raise ValueError("Banteng part has invalid winding or a degenerate face")


def upper(source, index, minimum=1000):
    samples = np.rint(np.vstack([source.vertices, source.triangles_center]) * GRID).astype(np.int64)
    lower = 0
    for point in samples.tolist():
        (num, den), _ = index.nearest(tuple(point))
        lower = max(lower, isqrt(num * 1_000_000 // (den * GRID**2)))
    threshold = max(minimum, (lower // 250 + 3) * 250)
    return full_upper(index, source.triangles, threshold)


@dataclass(frozen=True)
class FidelityControls:
    hull: str
    scale: float
    face_counts: tuple[int, int]
    part_count: int
    omission_mode: str = "omitted independent shallow well"
    validate_collar: Callable | None = None

    def mesh(self, points, faces):
        return trimesh.Trimesh(np.asarray(points) * float(self.scale), faces, process=False)


class NativeFidelity:
    def __init__(self, controls, source, derivative):
        self.controls = controls
        self.archive = source
        self.candidate = derivative["nativeCandidate"]
        self.retained = {part["originalPartIndex"]: part for part in derivative["parts"]}
        self.omitted = set(derivative["omittedBlindWellParts"])
        assert (len(source["faces"]), len(self.candidate["faces"])) == controls.face_counts
        assert self.retained.keys() | self.omitted == set(range(controls.part_count))
        assert not self.retained.keys() & self.omitted
        self.candidate_mesh = controls.mesh(self.candidate["vertices"], self.candidate["faces"])
        self.archive_mesh = controls.mesh(source["vertices"], source["faces"])
        self.candidate_index = grid_index(self.candidate_mesh)
        self.archive_index = grid_index(self.archive_mesh)

    def parts(self, owners, *, validate=None, read_depth=None):
        rows, depths = [], {}
        for index, owner in enumerate(owners):
            original = section(self.archive, owner)
            method = owner["creatorMethod"]
            old = self.controls.mesh(*original[:2])
            self.validate_surface(old, method, validate)
            if index in self.omitted:
                if method != "Mesh.well":
                    raise ValueError(f"A {self.controls.hull} omission is not a blind well")
                bounds = {"archiveToCandidate": upper(old, self.candidate_index)}
                if read_depth is not None:
                    depths[str(index)] = read_depth(original[0])
                mode = self.controls.omission_mode
            else:
                choice = self.retained[index]
                mode = choice["mode"]
                candidate = section(self.candidate, choice)
                bounds = self.retained_bounds(original, candidate, old, method, mode, validate)
            rows.append({"index": index, "name": owner["name"], "mode": mode, "verifiedUpperMillimetres": bounds})
        return rows, depths

    def retained_bounds(self, original, candidate, old, method, mode, validate):
        new = self.controls.mesh(*candidate[:2])
        self.validate_surface(new, method, validate)
        hull = self.controls.hull
        if set(candidate[2]) != set(original[2]):
            raise ValueError(f"{hull} material identifiers changed")
        if mode == "original":
            if candidate != original:
                raise ValueError(f"A fixed {hull} part differs from the source")
            return {"candidateToArchive": 0, "archiveToCandidate": 0}
        self.validate_resampling(original[0], candidate[0], method)
        return {"candidateToArchive": upper(new, self.archive_index),
                "archiveToCandidate": upper(old, self.candidate_index)}

    def validate_resampling(self, original, candidate, method):
        hull = self.controls.hull
        if method == "Mesh.torus / Mesh.raw" and self.controls.validate_collar is not None:
            self.controls.validate_collar(original, candidate)
            return
        if method != "Hull.loft / Hull.solid":
            raise ValueError(f"{hull} resampling affected an unrelated part")
        original_rings = [original[i:i + 12] for i in range(0, len(original), 12)]
        candidate_rings = [candidate[i:i + 4] for i in range(0, len(candidate), 4)]
        for first, second in zip(original_rings, candidate_rings, strict=True):
            if second != [first[i] for i in (0, 3, 6, 9)]:
                raise ValueError(f"{hull} retained ring station or extrema moved")

    @staticmethod
    def validate_surface(mesh, method, validate):
        if validate is None:
            solid(mesh)
        else:
            validate(mesh, method)


def compare(candidate_path):
    original = tomllib.loads((ORIGINAL / "resource.toml").read_text())["nativeDesign"]
    parts = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]["nativeDesign"]["parts"]
    controls = FidelityControls("Banteng", SCALE, (1332, 484), 35)
    fidelity = NativeFidelity(controls, original, json.loads(candidate_path.read_bytes()))
    rows, _ = fidelity.parts(parts)
    candidate = fidelity.candidate
    return {
        "originalArchivedNativeFaces": len(original["faces"]),
        "candidateNativeFaces": len(candidate["faces"]),
        "fixedParts": sum(item["mode"] == "original" for item in rows),
        "resampledParts": sum(item["mode"] == "resampled original longitudinal stations" for item in rows),
        "omittedBlindWellParts": len(fidelity.omitted),
        "fullUpperMillimetres": {
            key: max(row["verifiedUpperMillimetres"].get(key, 0) for row in rows)
            for key in ("candidateToArchive", "archiveToCandidate")
        },
        "parts": rows,
    }


def adaptive_upper(index, fan, target):
    centroids = np.mean(fan, axis=1)
    vertices = np.unique(fan.reshape(-1, 3), axis=0)
    lower = 0
    for point in np.rint(np.vstack([centroids, vertices]) * GRID).astype(np.int64).tolist():
        (num, den), _ = index.nearest(tuple(point))
        lower = max(lower, isqrt(num * 1_000_000 // (den * GRID**2)))
    refined = max(target, (lower // 250 + 3) * 250)
    return full_upper(index, fan, refined)


def reference_records(mode, scaled, support_ids, count):
    return load_reference_records(INTEGRATION / "REFERENCE-FANS.json", REFERENCE_FANS_SHA, REFERENCE_DIAGNOSTIC_SHA,
                                  mode, scaled, support_ids, count, "Banteng")


def envelope_fit(candidate_path):
    source = tomllib.loads((ORIGINAL / "resource.toml").read_text())
    parts = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]
    candidate = json.loads(candidate_path.read_bytes()) if candidate_path else None
    native = (
        (candidate["nativeCandidate"], candidate["parts"]) if candidate
        else (source["nativeDesign"], parts["nativeDesign"]["parts"])
    )
    slots, meshes = assemble((source["design"], parts["design"]["parts"]), native)
    scaled = np.array(meshes[0]["vertices"] + meshes[1]["vertices"]) * float(SCALE)
    support_ids = np.array(meshes[0]["groups"] + meshes[1]["groups"])
    records = reference_records("candidate" if candidate else "archive", scaled, support_ids, len(slots))
    fans = [validated_reference_fan(record, key, scaled, np.flatnonzero(support_ids == identifier), "Banteng")
            for (key, identifier), record in zip(slots.items(), records, strict=True)]
    targets = {"detailed": 1800, "archiveNative": 1800}
    original_native = source["nativeDesign"]
    references = {
        "detailed": (meshes[0]["vertices"], meshes[0]["triangles"]),
        "archiveNative": (original_native["vertices"], original_native["faces"]),
    }
    if candidate:
        targets["candidateNative"] = 2300
        references["candidateNative"] = (meshes[1]["vertices"], meshes[1]["triangles"])
    geometry = {
        lod: grid_index(trimesh.Trimesh(np.asarray(points) * float(SCALE), faces, process=False))
        for lod, (points, faces) in references.items()
    }
    rows = []
    for (name, ordinal), fan in zip(slots, fans, strict=True):
        rows.append({
            "part": name,
            "occurrence": ordinal,
            "upperMillimetres": {lod: adaptive_upper(index, scaled[fan], targets[lod]) for lod, index in geometry.items()},
        })
    return {
        "scope": "Candidate supports against both native references" if candidate else
                 "Frozen 1332-face native archive for comparison",
        "roundingMetres": .02,
        "minimumRefinementTargetsMillimetres": targets,
        "fullUpperMillimetres": {lod: max(row["upperMillimetres"][lod] for row in rows) for lod in targets},
        "pieces": rows,
    }



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", choices=("archive-fit", "candidate-fit", "candidate-fidelity"))
    args = parser.parse_args()
    build()
    candidate = ORIGINAL / "SH052-project-candidate.json"
    if args.report == "candidate-fidelity":
        report = compare(candidate)
    else:
        report = envelope_fit(candidate if args.report == "candidate-fit" else None)
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
