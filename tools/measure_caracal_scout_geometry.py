"""Measure the separate SH053 project candidate and both original references."""

import argparse
import json
import sys
import tomllib

import numpy as np
import trimesh

from caracal_scout_art_mesh import SCALE, assemble
from measure_banteng_geometry import (
    FidelityControls, NativeFidelity, adaptive_upper, section as section, solid as solid, upper as upper,
)
from measure_lanner_geometry import load_reference_records, validated_reference_fan
from prepare_caracal_scout_geometry import INTEGRATION, ORIGINAL, build
from vulture_mk_i_exact_fit import grid_index


REFERENCE_FANS_SHA = "57d334ca12d86a668931951936c113f6c22c7006ddcc1487b7b4fca633d2b2d6"
REFERENCE_DIAGNOSTIC_SHA = "cea0652cd77665eb472e89d35f59bfbbf8d9271b1fc2c3e6bd2254065af76539"


HULL_NAME = "Caracal Scout"


def compare(candidate_path):
    original = tomllib.loads((ORIGINAL / "resource.toml").read_text())["nativeDesign"]
    parts = json.loads((INTEGRATION / "ORIGINAL-OWNERSHIP.json").read_bytes())["models"]["nativeDesign"]["parts"]
    controls = FidelityControls(HULL_NAME, SCALE, (1380, 492), 39)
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


def reference_records(mode, scaled, support_ids, count):
    return load_reference_records(INTEGRATION / "REFERENCE-FANS.json", REFERENCE_FANS_SHA, REFERENCE_DIAGNOSTIC_SHA,
                                  mode, scaled, support_ids, count, HULL_NAME)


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
    fans = [validated_reference_fan(record, key, scaled, np.flatnonzero(support_ids == identifier), HULL_NAME)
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
                 "Frozen 1380-face native archive for comparison",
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
    candidate = ORIGINAL / "SH053-project-candidate.json"
    if args.report == "candidate-fidelity":
        report = compare(candidate)
    else:
        report = envelope_fit(candidate if args.report == "candidate-fit" else None)
    sys.stdout.buffer.write((json.dumps(report, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
