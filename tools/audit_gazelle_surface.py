"""Independent rounded-union bounds for the two SH019 source surfaces."""

import numpy as np

import original_hull_surface as surface
from prepare_gazelle import ASSETS, COUNTS, MANIFEST_SHA, ROOT, require
from verify_gazelle_fit import read_source

OUTPUT = ROOT / "integration/sh019-gazelle/SURFACE-FIT.json"
TARGET_MM = {"detailed": 700, "nativeCandidate": 1400}


def read_inputs(folder):
    manifest, vertices, faces, groups, _, point_ids, labels=read_source(folder)
    require(len(labels)==len(groups)==37,"Changed piece count")
    return manifest,labels,np.asarray(vertices),np.asarray(faces),point_ids


def measure(folder):
    manifest, labels, vertices, faces, point_ids = read_inputs(folder)
    return surface.measure_groups(manifest, labels, vertices, faces, point_ids, COUNTS, TARGET_MM, MANIFEST_SHA)


def main():
    surface.run_cli(__doc__, ASSETS, measure, OUTPUT.write_text)


if __name__ == "__main__":
    main()
