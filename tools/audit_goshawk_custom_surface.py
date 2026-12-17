"""Independent rounded-union bounds for the two SH010 source surfaces."""

import argparse
import json
from pathlib import Path

import original_hull_surface as surface
from prepare_goshawk_custom import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, ROOT

OUTPUT = ROOT / "integration/sh010-goshawk-custom/SURFACE-FIT.json"
TARGET_MM = {"detailed": 800, "nativeCandidate": 1197}


def read_inputs(folder):
    return surface.read_inputs(
        folder, hull="SH010", manifest_sha=MANIFEST_SHA, magic=MAGIC,
        counts=COUNTS, piece_count=73,
    )


def measure(folder):
    return surface.measure(read_inputs(folder), COUNTS, TARGET_MM, MANIFEST_SHA)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--assets",type=Path,default=ASSETS)
    parser.add_argument("--write",action="store_true")
    args = parser.parse_args()
    result = measure(args.assets)
    output = json.dumps(result,indent=2,allow_nan=False)+"\n"
    if args.write:
        OUTPUT.write_text(output)
    else:
        print(output,end="")


if __name__ == "__main__":
    main()
