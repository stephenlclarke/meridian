"""Independent, positive separating-plane and SH028 contact evidence for SH015."""

import argparse
import json

from original_hull_station_fit import ClearanceChannel, same_witness, verify as verify_station_fit
from prepare_raven import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT, json_bytes, require

DESTINATION = ROOT / "integration/sh015-raven/FIT-WITNESS.json"


def verify():
    return verify_station_fit(
        ASSETS, ROOT, hull="SH015", manifest_sha=MANIFEST_SHA, magic_bytes=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT, aligned_minimum=40,
        off_minimum=9, rail_vertex=96,
        channel=ClearanceChannel(
            "forwardChannels",
            (
                [(-7.5 - 0.15, 1, 10), (-7.5 + 0.15, 1, 10), (-7.5, 1.3, 10)],
                [(7.5 - 0.15, 1, 10), (7.5 + 0.15, 1, 10), (7.5, 1.3, 10)],
            ),
            travel=8, minimum=0.74,
        ),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    result = verify()
    if args.write:
        DESTINATION.parent.mkdir(parents=True, exist_ok=True)
        DESTINATION.write_bytes(json_bytes(result))
    else:
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH015 independent fit witness changed")
    print("SH015 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
