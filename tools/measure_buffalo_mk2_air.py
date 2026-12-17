"""Replay the independent measured fit of both original Buffalo Mk II meshes."""
import json

from buffalo_fit_replay import load
from hull_fit_replay import measured_surface
from prepare_buffalo_mk2_geometry import FOLDER


def measure():
    positions, names, groups, meshes = load(FOLDER)
    return measured_surface(positions, names, groups, meshes, {"detailed": 2400, "nativeCandidate": 4300}, "SH014")


if __name__ == "__main__":
    print(json.dumps(measure(), indent=2))
