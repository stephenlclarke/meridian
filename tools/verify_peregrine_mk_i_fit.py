"""Independent, positive separating-plane and SH028 contact evidence for SH022."""

import argparse
import json

from original_hull_station_fit import ClearanceChannel, same_witness, verify as verify_station_fit
from prepare_peregrine_mk_i import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT, json_bytes, require

DESTINATION = ROOT / "integration/sh022-peregrine-mk-i/FIT-WITNESS.json"


def verify():
    return verify_station_fit(
        ASSETS, ROOT, hull="SH022", manifest_sha=MANIFEST_SHA, magic_bytes=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT, aligned_minimum=41.6,
        off_minimum=4.05, full_off_minimum=3.23,
        rail_vertex=96,
        channel=ClearanceChannel(
            "bowGapChannel", ([(-0.15, -0.65, 19.0), (0.15, -0.65, 19.0), (0.0, -0.35, 19.0)],),
            travel=10, minimum=2.71,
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
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH022 independent fit witness changed")
    print("SH022 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
