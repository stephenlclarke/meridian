"""Independent, positive separating-plane and SH028 contact evidence for SH010."""

import argparse
import json

from original_hull_station_fit import ClearanceChannel, same_witness, verify as verify_station_fit
from prepare_goshawk_custom import ASSETS, COUNTS, MAGIC, MANIFEST_SHA, ROOT, json_bytes, require

DESTINATION = ROOT / "integration/sh010-goshawk-custom/FIT-WITNESS.json"


def verify():
    return verify_station_fit(
        ASSETS, ROOT, hull="SH010", manifest_sha=MANIFEST_SHA, magic_bytes=MAGIC,
        counts=COUNTS, piece_count=73, aligned_minimum=40,
        off_minimum=10,
        rail_vertex=6,
        channel=ClearanceChannel(
            "forwardChannel", ([(-0.15, -1.65, 14.0), (0.15, -1.65, 14.0), (0.0, -1.35, 14.0)],),
            travel=10, minimum=1.4,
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
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH010 independent fit witness changed")
    print("SH010 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
