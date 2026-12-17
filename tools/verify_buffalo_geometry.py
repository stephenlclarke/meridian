"""Check SH013 openings, opaque bridge attachment and actual SH028 source contact."""
from fractions import Fraction
import json

from buffalo_contact_replay import ROOT, lip_intersection, planes_mm
from buffalo_contact_replay import verify as verify_contact

__all__ = ["ROOT", "lip_intersection", "planes_mm", "verify"]


def verify():
    return verify_contact(
        'integration/sh013-buffalo/FIXTURES.json', 'assets/fleet/sh013',
        joint_y=(Fraction(32, 5), Fraction(69, 10)), joint_z=(Fraction(51, 4), Fraction(53, 4)),
        corridor_minimum=1650, aligned_minimum=26_900,
    )


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
