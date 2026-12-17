"""Independent rounded-union bounds for the two SH021 source surfaces."""

import original_hull_surface as surface
from prepare_zebra import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT

OUTPUT = ROOT / "integration/sh021-zebra/SURFACE-FIT.json"
TARGET_MM = {"detailed": 1000, "nativeCandidate": 1600}


def read_inputs(folder):
    return surface.read_inputs(
        folder, hull="SH021", manifest_sha=MANIFEST_SHA, magic=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT,
    )


def measure(folder):
    return surface.measure(read_inputs(folder), COUNTS, TARGET_MM, MANIFEST_SHA)


def main():
    surface.run_cli(__doc__, ASSETS, measure, lambda output: OUTPUT.write_bytes(output.encode("utf-8")))


if __name__ == "__main__":
    main()
