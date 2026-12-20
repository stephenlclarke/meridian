"""Measure SH051 candidate fidelity and rounded supports against the archived art."""

import argparse
import json
from math import isqrt
import sys
import tomllib

import numpy as np
import trimesh

from jackal_art_mesh import SCALE, assemble
from measure_goshawk_surface_fit import GRID
from measure_lanner_geometry import load_reference_records, validated_reference_fan
from prepare_jackal_geometry import INTEGRATION, ORIGINAL, build
from vulture_mk_i_exact_fit import full_upper, grid_index


EXPECTED_CHANGED = {0, 7, 12, 17, 20, 21, 23, 24}
REFERENCE_FANS_SHA = "88019ec37230184f4c4d664d574fd23a0f1357b342e5dd604af39a3d24f3b551"
REFERENCE_DIAGNOSTIC_SHA = "d697cc3765f841127cdd46e75263d5b465c5b7e60b6d4384285be89fcfc94ab5"


def compare(candidate_path):
    from retained_hull_fidelity import RetainedPartProfile, retained_part_report

    original = tomllib.loads((ORIGINAL / "resource.toml").read_text())["nativeDesign"]
    ownership = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]["nativeDesign"]["parts"]
    candidate_doc = json.loads(candidate_path.read_bytes())
    profile = RetainedPartProfile("Jackal", SCALE, 940, 25, frozenset(EXPECTED_CHANGED))
    return retained_part_report(original, ownership, candidate_doc, profile)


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
                                  mode, scaled, support_ids, count, "Jackal")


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
    fans = [validated_reference_fan(record, key, scaled, np.flatnonzero(support_ids == identifier), "Jackal")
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
                 "Frozen 940-face native archive for comparison",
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
    candidate = ORIGINAL / "SH051-candidate.json"
    if args.report == "candidate-fidelity":
        report = compare(candidate)
    else:
        report = envelope_fit(candidate if args.report == "candidate-fit" else None)
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
