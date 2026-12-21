"""Reproduce the original Tapir Mk II inspection candidate."""

from fractions import Fraction

from prepare_tapir_mk_ii import INTEGRATION, ORIGINAL
from tapir_candidate_replay import replay_candidate

SCALE = float(Fraction(7600000, 252127))
SOURCE_SHA256 = "280c0ad039985f509ccb4c4f3778c3c2f4ca2e81ae9db60af69c623e4f9ac16c"
OWNER_SHA256 = "3720ad2f6ffc46ff1673f5649f0980101a33054dc87a8e3b271d5d0a1efc753a"


def main():
    replay_candidate(
        label="Tapir Mk II", hull_id="SH106", scale=SCALE,
        source_sha256=SOURCE_SHA256, owner_sha256=OWNER_SHA256,
        original_path=ORIGINAL, integration=INTEGRATION,
    )


if __name__ == "__main__":
    main()
