"""Reproduce the original Tapir Shuttle inspection candidate."""

from fractions import Fraction

from prepare_tapir_shuttle import INTEGRATION, ORIGINAL
from tapir_candidate_replay import replay_candidate

SCALE = float(Fraction(1900, 61))
SOURCE_SHA256 = "86315197347263bc0e94b7ad76792cfef8144f3ae4a3f02df35b63a9d7664063"
OWNER_SHA256 = "cf07abbc396a3d65644a1f231d467278057b97256ab114e41f4f1c652da85dcb"


def main():
    replay_candidate(
        label="Tapir Shuttle", hull_id="SH105", scale=SCALE,
        source_sha256=SOURCE_SHA256, owner_sha256=OWNER_SHA256,
        original_path=ORIGINAL, integration=INTEGRATION,
    )


if __name__ == "__main__":
    main()
