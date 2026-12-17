"""Check SH014 openings, opaque bridge attachment and actual SH028 source contact."""
from fractions import Fraction
import json

from buffalo_contact_replay import ROOT, lip_intersection, planes_mm
from buffalo_contact_replay import verify as verify_contact

__all__ = ["ROOT", "lip_intersection", "planes_mm", "verify"]


def verify():
    return verify_contact(
        'integration/sh014-buffalo-mk2/FIXTURES.json', 'assets/fleet/sh014',
        joint_y=(Fraction(181, 20), Fraction(191, 20)), joint_z=(Fraction(19), Fraction(39, 2)),
        corridor_minimum=2200, aligned_minimum=11_800,
    )


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2))
