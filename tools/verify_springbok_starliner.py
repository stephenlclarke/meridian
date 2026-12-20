"""Replay Springbok Starliner's exact original arc, contacts and clearances."""

import sys

from prepare_springbok_starliner import (
    APERTURE_X, BOW_GAP_Z, INTEGRATION, ORIGINAL, RING_SAMPLING, collision_inputs, encode_json, load_source, prepare,
)
from split_arc_source_proof import OriginalArcLayout, verify_arc_source


LAYOUT = OriginalArcLayout("SH088", "Springbok Starliner", RING_SAMPLING, BOW_GAP_Z, APERTURE_X,
                           frozenset({(0,6),(0,7),(0,10),(0,13),(1,6),(1,7),(1,8),(1,10),(1,13),(8,9),(10,11),(13,14)}))


def verify():
    _, _, _, _, names, scaled = collision_inputs()
    _, _, _, _, part_sets = load_source()
    return verify_arc_source(ORIGINAL, INTEGRATION, prepare(), names, scaled, part_sets, LAYOUT)


if __name__ == "__main__":
    sys.stdout.buffer.write(encode_json(verify()))
