"""Independent, positive separating-plane and SH028 contact evidence for SH017."""

import argparse
import json

from original_hull_station_fit import ClearanceChannel, same_witness, verify as verify_station_fit
from prepare_mole_prospector import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT, json_bytes, require

DESTINATION = ROOT / "integration/sh017-mole-prospector/FIT-WITNESS.json"


def verify():
    return verify_station_fit(
        ASSETS, ROOT, hull="SH017", manifest_sha=MANIFEST_SHA, magic_bytes=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT, aligned_minimum=40,
        off_minimum=1.5, full_off_minimum=0.69, rail_vertex=1776,
        channel=ClearanceChannel(
            "toolCradleChannel", ([(-0.15, -4, 17), (0.15, -4, 17), (0, -3.7, 17)],),
            travel=8, minimum=2.72,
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
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH017 independent fit witness changed")
    print("SH017 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
