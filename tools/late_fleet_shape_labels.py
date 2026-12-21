"""Ordered names for repeated nozzle and canopy assemblies in the original fleet."""


def nozzle_labels(side):
    return (f"{side} nozzle",) * 3


CANOPY_AND_SERVICES = (
    "canopy",
    "canopy ridge",
    *(
        name
        for side in ("port", "starboard")
        for name in (
            f"{side} service line",
            f"{side} instrument housing",
            *(f"{side} louvre {louvre}" for louvre in range(1, 6)),
        )
    ),
)
