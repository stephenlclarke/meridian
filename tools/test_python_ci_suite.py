"""Keep portability selection and coverage sharding independent."""

from collections import Counter
import importlib.util
from pathlib import Path
import unittest

import test_hull_measurement_replays as replays
import test_hull_studio as studio


script = Path(__file__).resolve().parents[1] / ".github/scripts/python_ci_suite.py"
spec = importlib.util.spec_from_file_location("python_ci_suite", script)
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class PythonCISuiteTests(unittest.TestCase):
    def test_native_preserves_ordinary_tests_and_reduces_only_repeated_work(self):
        loader = unittest.TestLoader()
        replay = loader.loadTestsFromTestCase(replays.HullMeasurementReplays)
        ordinary = loader.loadTestsFromTestCase(replays.ReplayHarnessTests)
        windows_studio = loader.loadTestsFromTestCase(studio.HullStudioTests)
        keep = {test.id() for test in runner.cases(unittest.TestSuite((replay, ordinary)))}
        studio_cases = {test.id() for test in runner.cases(windows_studio)}

        for name, expected in (("macos", keep | studio_cases), ("windows", keep)):
            with self.subTest(platform=name):
                complete = unittest.TestSuite((replay, ordinary, windows_studio))
                selected = list(runner.cases(runner.platform_suite(complete, name)))
                self.assertEqual({test.id() for test in selected}, expected)
                for case in selected:
                    if isinstance(case, replays.HullMeasurementReplays):
                        self.assertTrue(case.verify_all_pins)
                        method = case.id().rsplit(".", 1)[-1]
                        expected_hulls = None if name == "windows" else runner.NATIVE_REPLAYS[method]
                        self.assertEqual(case.receipt_hulls, expected_hulls)

    def test_single_shard_preserves_all_tests_and_replay_receipts(self):
        loader = unittest.TestLoader()
        complete = unittest.TestSuite((loader.loadTestsFromTestCase(replays.HullMeasurementReplays),
                                       loader.loadTestsFromTestCase(replays.ReplayHarnessTests),
                                       loader.loadTestsFromTestCase(studio.HullStudioTests)))
        selected = list(runner.cases(runner.shard(complete, 0, 1)))
        self.assertEqual([test.id() for test in selected], [test.id() for test in runner.cases(complete)])
        for test in selected:
            if isinstance(test, replays.HullMeasurementReplays):
                self.assertTrue(test.verify_all_pins)
                self.assertEqual(test.receipt_shard, (0, 1))
                self.assertIsNone(test.receipt_hulls)

    def test_ordinary_tests_run_once_and_each_replay_gets_every_shard(self):
        loader = unittest.TestLoader()
        first = loader.loadTestsFromTestCase(replays.HullMeasurementReplays)
        second = loader.loadTestsFromTestCase(replays.ReplayHarnessTests)
        first_ids = {test.id() for test in runner.cases(first)}
        second_ids = {test.id() for test in runner.cases(second)}
        seen = Counter()
        partitions = {identity: set() for identity in first_ids}
        for index in range(4):
            complete = unittest.TestSuite((loader.loadTestsFromTestCase(replays.HullMeasurementReplays),
                                           loader.loadTestsFromTestCase(replays.ReplayHarnessTests)))
            for test in runner.cases(runner.shard(complete, index, 4)):
                identity = test.id()
                seen[identity] += 1
                if identity in first_ids:
                    self.assertTrue(test.verify_all_pins)
                    partitions[identity].add(test.receipt_shard)
        self.assertEqual(seen, Counter({**dict.fromkeys(first_ids, 4), **dict.fromkeys(second_ids, 1)}))
        self.assertTrue(all(shards == {(index, 4) for index in range(4)} for shards in partitions.values()))
        self.assertEqual(replays.HullMeasurementReplays.receipt_shard, (0, 1))
