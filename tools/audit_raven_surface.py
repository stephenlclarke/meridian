"""Independent rounded-union bounds for the two SH015 source surfaces."""

import original_hull_surface as surface
from prepare_raven import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT

OUTPUT = ROOT / "integration/sh015-raven/SURFACE-FIT.json"
TARGET_MM = {"detailed": 900, "nativeCandidate": 1500}


def read_inputs(folder):
    return surface.read_inputs(
        folder, hull="SH015", manifest_sha=MANIFEST_SHA, magic=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT,
    )


def measure(folder):
    return surface.measure(read_inputs(folder), COUNTS, TARGET_MM, MANIFEST_SHA)


def main():
    surface.run_cli(__doc__, ASSETS, measure, OUTPUT.write_text)


if __name__ == "__main__":
    main()
