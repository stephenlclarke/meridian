"""Compare fixed and resampled parts with their original native mesh."""

from collections import Counter
from dataclasses import dataclass
from math import isqrt

import numpy as np
import trimesh

from hull_candidate_replay import section
from measure_goshawk_surface_fit import GRID
from vulture_mk_i_exact_fit import full_upper, grid_index


@dataclass(frozen=True)
class RetainedPartProfile:
    hull: str
    scale: float
    original_faces: int
    part_count: int
    resampled: frozenset[int]


def closed_surface(points, triangles, scale):
    if {index for triangle in triangles for index in triangle} != set(range(len(points))):
        raise ValueError("Unreferenced part vertex")
    directed = Counter((a, b) for a, b, c in triangles for a, b in ((a, b), (b, c), (c, a)))
    if not all(count == directed[(b, a)] == 1 for (a, b), count in directed.items()):
        raise ValueError("Source part has an open or inconsistently wound edge")
    geometry = trimesh.Trimesh(np.asarray(points) * float(scale), triangles, process=False)
    if not (geometry.area_faces > 0).all():
        raise ValueError("Source part has a degenerate face")
    return geometry


def directed_upper(source, target):
    index = grid_index(target)
    lower = 0
    for point in np.rint(source.vertices * GRID).astype(np.int64).tolist():
        (numerator, denominator), _ = index.nearest(tuple(point))
        lower = max(lower, isqrt(numerator * 1_000_000 // (denominator * GRID**2)))
    refinement_target = max(500, (lower // 250 + 2) * 250)
    return full_upper(index, source.triangles, refinement_target)


def fixed_target_upper(source, target):
    return full_upper(grid_index(target), source.triangles, 500)


def compare_parts(before, after, *, resampled, profile, measure):
    original = closed_surface(before[0], before[1], profile.scale)
    candidate = closed_surface(after[0], after[1], profile.scale)
    if set(before[2]) != set(after[2]):
        raise ValueError(f"A {profile.hull} candidate part changed its original material set")
    if before == after:
        if resampled:
            raise ValueError("Candidate did not resample a declared curved part")
        return {"candidateToArchive": 0, "archiveToCandidate": 0}
    if not resampled:
        raise ValueError(f"A fixed {profile.hull} candidate part changed source coordinates, faces, materials or UVs")
    return {"candidateToArchive": measure(candidate, original), "archiveToCandidate": measure(original, candidate)}


def retained_part_report(original, ownership, candidate_doc, profile, measure=directed_upper):
    candidate, parts = candidate_doc["nativeCandidate"], candidate_doc["parts"]
    if len(original["faces"]) != profile.original_faces or not 0 < len(candidate["faces"]) <= 512:
        raise ValueError(f"{profile.hull} original or candidate face budget differs")
    if len(parts) != len(ownership) or len(parts) != profile.part_count:
        raise ValueError(f"{profile.hull} candidate did not preserve all original parts")
    rows = []
    for index, (old, new) in enumerate(zip(ownership, parts, strict=True)):
        if old["name"] != new["name"]:
            raise ValueError(f"{profile.hull} candidate part identity changed")
        before, after = section(original, old), section(candidate, new)
        bounds = compare_parts(before, after, resampled=index in profile.resampled, profile=profile, measure=measure)
        rows.append({
            "index": index, "name": old["name"], "originalFaces": len(before[1]),
            "candidateFaces": len(after[1]), "verifiedUpperMillimetres": bounds,
        })
    return {
        "originalArchivedNativeFaces": len(original["faces"]), "candidateNativeFaces": len(candidate["faces"]),
        "archiveWithin512FaceBudget": False, "nativeCandidateWithin512FaceBudget": True, "parts": rows,
    }
