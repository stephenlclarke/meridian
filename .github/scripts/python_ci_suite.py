"""Select native replay work or a shard of the complete Python suite."""

import argparse
from pathlib import Path
import sys
import unittest


TOOLS = Path(__file__).resolve().parents[2] / "tools"

REPLAY_CLASS = "test_hull_measurement_replays.HullMeasurementReplays"
NATIVE_REPLAYS = {
    "test_frozen_fit_and_difference_are_recomputed_byte_for_byte": frozenset({
        "sh036-zebu", "sh041-serval-fighter", "sh066-rabbit-explorer",
        "sh105-tapir-shuttle", "sh106-tapir-mk-ii",
    }),
    # The archived triangulations guard against facet-diagonal drift across OSs.
    "test_archive_candidate_and_fidelity_are_recomputed_byte_for_byte": None,
}


def cases(suite):
    for item in suite:
        if isinstance(item, unittest.TestSuite):
            yield from cases(item)
        else:
            yield item


def platform_suite(suite, platform):
    selected = unittest.TestSuite()
    for test in cases(suite):
        kind = type(test)
        if platform == "windows" and kind.__module__ == "test_hull_studio":
            # Studio already runs in the Windows compatibility and coverage steps.
            continue
        if f"{kind.__module__}.{kind.__qualname__}" == REPLAY_CLASS:
            test.verify_all_pins = True
            method = test.id().rsplit(".", 1)[-1]
            test.receipt_hulls = None if platform == "windows" else NATIVE_REPLAYS[method]
        selected.addTest(test)
    return selected


def shard(suite, index, count):
    selected = unittest.TestSuite()
    modules = {}
    for test in cases(suite):
        kind = type(test)
        if f"{kind.__module__}.{kind.__qualname__}" == REPLAY_CLASS:
            test.verify_all_pins = True
            test.receipt_shard = index, count
            selected.addTest(test)
        elif modules.setdefault(kind.__module__, len(modules)) % count == index:
            selected.addTest(test)
    return selected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true", help="List the selected test identities without running them")
    modes = parser.add_subparsers(dest="mode", required=True)
    platform = modes.add_parser("platform")
    platform.add_argument("os", choices=("macos", "windows"))
    partition = modes.add_parser("shard")
    partition.add_argument("index", type=int)
    partition.add_argument("count", type=int)
    arguments = parser.parse_args()

    sys.path.insert(0, str(TOOLS))
    loader = unittest.TestLoader()
    complete = loader.discover(str(TOOLS), pattern="test_*.py")
    if arguments.mode == "platform":
        selected = platform_suite(complete, arguments.os)
    else:
        if not 0 <= arguments.index < arguments.count:
            parser.error("the shard index must be between zero and count minus one")
        selected = shard(complete, arguments.index, arguments.count)
    if loader.errors:
        raise SystemExit("\n".join(loader.errors))
    if not selected.countTestCases():
        raise SystemExit("No Python tests selected")
    if arguments.list:
        for test in cases(selected):
            print(test.id())
        return 0
    return 0 if unittest.TextTestRunner(verbosity=2).run(selected).wasSuccessful() else 1


if __name__ == "__main__":
    raise SystemExit(main())
