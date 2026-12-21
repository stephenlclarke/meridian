"""Measure the separate Saiga project candidate and both original references."""

from fractions import Fraction
import argparse
import json
from math import isqrt
import sys
import tomllib

import numpy as np
import trimesh

from measure_banteng_geometry import FidelityControls, NativeFidelity, adaptive_upper, solid, upper
from prepare_banteng_candidate import closed
from measure_lanner_geometry import load_reference_records, validated_reference_fan
from prepare_saiga_geometry import INTEGRATION, ORIGINAL, build
from saiga_art_mesh import SCALE, assemble, collision_groups
from verify_saiga_geometry import load_collision
from vulture_mk_i_exact_fit import grid_index


REFERENCE_FANS_SHA = "fb601692968be7a17beff20d315f8cc4d9ad8de05484a24c38c9c4ae7c7c70a7"
REFERENCE_DIAGNOSTIC_SHA = "e13756e5b349b4595b1a4852f854998b641e7689febdff2d830739be8f57f546"


def surface(section_data):
    points, faces = section_data[:2]
    return trimesh.Trimesh(np.asarray(points) * float(SCALE), faces, process=False)


def outward_mm(squared_distance):
    distance = squared_distance * 1_000_000
    lower = isqrt(distance.numerator // distance.denominator)
    return lower + (lower * lower < distance)


def well_depth(points):
    if len(points) != 12:
        raise ValueError("Changed Saiga blind well topology")
    squared = [
        sum((Fraction(str(a)) - Fraction(str(b)))**2 for a, b in zip(mouth, floor, strict=True)) * SCALE**2
        for mouth, floor in zip(points[:4], points[-4:], strict=True)
    ]
    if min(squared) <= 0:
        raise ValueError("Changed Saiga blind well depth")
    return {"mouthToFloorUpperMillimetres": [outward_mm(value) for value in squared]}


def projection_deltas(reference, candidate):
    direction_steps = ((1, 0), (2, 1), (1, 1), (1, 2), (0, 1), (-1, 2), (-1, 1), (-2, 1))
    directions = direction_steps + tuple((-x, -y) for x, y in direction_steps)
    original = [tuple(Fraction(str(value)) * SCALE for value in point) for point in reference["vertices"]]
    reduced = [tuple(Fraction(str(value)) * SCALE for value in point) for point in candidate["vertices"]]
    offsets = {}
    for name, first, second in (("xy", 0, 1), ("xz", 0, 2), ("yz", 1, 2)):
        measured = []
        for x, y in directions:
            upper = max(x * point[first] + y * point[second] for point in original)
            lower = max(x * point[first] + y * point[second] for point in reduced)
            measured.append(outward_mm((upper - lower)**2 / (x*x + y*y)))
        offsets[name] = max(measured)
    axis_offsets = [
        [outward_mm((edge(v[i] for v in original) - edge(v[i] for v in reduced))**2)
         for edge in (min, max)]
        for i in range(3)
    ]
    return {"axisExtremaAbsoluteDeltaMillimetres": axis_offsets, "maxSampledSilhouetteOffsetMillimetres": offsets}


def validate_surface(mesh, creator_method):
    if creator_method != "Mesh.torus / Mesh.raw":
        solid(mesh)
        return
    closed(mesh.vertices, mesh.faces)
    undirected = {tuple(sorted((a,b))) for a,b,c in mesh.faces.tolist() for a,b in ((a,b),(b,c),(c,a))}
    if len(mesh.vertices) - len(undirected) + len(mesh.faces) != 0 or mesh.volume <= 0 or not np.all(mesh.area_faces > 0):
        raise ValueError("Saiga collar lost its closed genus-one topology")


def validate_collar(original, candidate):
    expected = [original[station * 8 + side] for station in range(0, 24, 3) for side in range(0, 8, 2)]
    if candidate != expected:
        raise ValueError("Saiga collar projection extrema changed")


def compare(candidate_path):
    source = tomllib.loads((ORIGINAL / "resource.toml").read_text())
    original = source["nativeDesign"]
    detailed = source["design"]
    parts = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]["nativeDesign"]["parts"]
    controls = FidelityControls("Saiga", SCALE, (1720, 512), 28,
                               "omitted independent inboard blind well", validate_collar)
    fidelity = NativeFidelity(controls, original, json.loads(candidate_path.read_bytes()))
    whole_detail = surface((detailed["vertices"], detailed["faces"]))
    detail_index = grid_index(whole_detail)
    rows, depths = fidelity.parts(parts, read_depth=well_depth, validate=validate_surface)
    candidate = fidelity.candidate
    archived_projection = projection_deltas(original, candidate)
    if any(any(row) for row in archived_projection["axisExtremaAbsoluteDeltaMillimetres"]):
        raise ValueError("Saiga candidate moved the archived native axis extrema")
    return {
        "originalArchivedNativeFaces": len(original["faces"]),
        "candidateNativeFaces": len(candidate["faces"]),
        "fixedParts": sum(item["mode"] == "original" for item in rows),
        "resampledParts": sum(item["mode"] == "resampled original longitudinal stations" for item in rows),
        "resampledCollars": sum(item["mode"] == "resampled original toroidal rings" for item in rows),
        "omittedBlindWellParts": len(fidelity.omitted),
        "omittedWellDepths": depths,
        "silhouette": {
            "directionsPerOrthographicView": 16,
            "againstArchivedNative": archived_projection,
            "againstDetailed": projection_deltas(detailed, candidate),
        },
        "fullUpperMillimetres": {
            key: max(row["verifiedUpperMillimetres"].get(key, 0) for row in rows)
            for key in ("candidateToArchive", "archiveToCandidate")
        } | {
            "candidateToDetailed": upper(fidelity.candidate_mesh, detail_index),
            "detailedToCandidate": upper(whole_detail, fidelity.candidate_index),
        },
        "archivedOriginalComparisonUpperMillimetres": {
            "archivedNativeToDetailed": upper(fidelity.archive_mesh, detail_index),
            "detailedToArchivedNative": upper(whole_detail, fidelity.archive_index),
        },
        "parts": rows,
    }


def measure_fit(use_candidate):
    source = tomllib.loads((ORIGINAL / "resource.toml").read_text())
    original_parts = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]
    detailed = source["design"], original_parts["design"]["parts"]
    archived = source["nativeDesign"], original_parts["nativeDesign"]["parts"]
    targets = {"detailed": 1800, "archiveNative": 2000}
    references = {"detailed": detailed[0], "archiveNative": archived[0]}
    if use_candidate:
        raw_points, _, _, groups = load_collision()
        candidate = json.loads((ORIGINAL / "SH061-project-candidate.json").read_bytes())
        targets["candidateNative"] = 2400
        references["candidateNative"] = candidate["nativeCandidate"]
    else:
        artwork_slots, meshes = assemble(detailed, archived)
        groups = collision_groups(detailed, archived, artwork_slots, meshes, archived=True)
        raw_points = [
            [coordinate * float(SCALE) for coordinate in point]
            for mesh in meshes for point in mesh["vertices"]
        ]
    points = np.array(raw_points)
    mode = "candidate" if use_candidate else "archive"
    membership = np.concatenate(list(groups.values()))
    records = load_reference_records(INTEGRATION / "REFERENCE-FANS.json", REFERENCE_FANS_SHA,
                                     REFERENCE_DIAGNOSTIC_SHA, mode, points, membership, len(groups), "Saiga")
    indices = {
        lod: grid_index(surface((mesh["vertices"], mesh["faces"])))
        for lod, mesh in references.items()
    }
    rows = {}
    for (name, group), record in zip(groups.items(), records, strict=True):
        fan = validated_reference_fan(record, (name, 1), points, np.array(group), "Saiga")
        rows[name] = {lod: adaptive_upper(index, points[fan], targets[lod]) for lod, index in indices.items()}
    return {
        "roundingMetres": .02, "minimumRefinementTargetsMillimetres": targets,
        "fullUpperMillimetres": {lod: max(row[lod] for row in rows.values()) for lod in targets},
        "pieces": rows,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", choices=("archive-fit", "candidate-fit", "candidate-fidelity"))
    args = parser.parse_args()
    build()
    if args.report == "candidate-fidelity":
        result = compare(ORIGINAL / "SH061-project-candidate.json")
    else:
        result = measure_fit(args.report == "candidate-fit")
    sys.stdout.buffer.write((json.dumps(result, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
