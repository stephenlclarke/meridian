"""Run the crate-owned original-five host tests with the standard asset checks."""

from pathlib import Path
from unittest import TestLoader


def load_tests(_loader, _tests, _pattern):
    folder = Path(__file__).resolve().parents[1] / 'crates' / 'meridian-geometry' / 'tools'
    loader = TestLoader()
    loader.testNamePatterns = _loader.testNamePatterns
    return loader.discover(str(folder), pattern='test_run_original_five.py')
