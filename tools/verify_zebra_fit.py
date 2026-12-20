"""Independent, positive separating-plane and SH028 contact evidence for SH021."""

import argparse
import json

from original_hull_station_fit import ClearanceChannel, same_witness, verify as verify_station_fit
from prepare_zebra import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, PIECE_COUNT, ROOT, json_bytes, require

DESTINATION = ROOT / "integration/sh021-zebra/FIT-WITNESS.json"


def verify():
    return verify_station_fit(
        ASSETS, ROOT, hull="SH021", manifest_sha=MANIFEST_SHA, magic_bytes=MAGIC,
        counts=COUNTS, piece_count=PIECE_COUNT, aligned_minimum=39.6,
        off_minimum=3.79, full_off_minimum=2.97,
        rail_vertex=96,
        channel=ClearanceChannel(
            "freightTrenchChannel", ([(-0.15, -2.1, 20.0), (0.15, -2.1, 20.0), (0.0, -1.8, 20.0)],),
            travel=40, minimum=1.37,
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
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH021 independent fit witness changed")
    print("SH021 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
