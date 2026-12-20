"""Exercise maintained source verifiers with their authenticated historical inputs."""

from contextlib import redirect_stdout
import importlib.util
import io
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch


TOOLS = Path(__file__).resolve().parents[1] / "crates/meridian-geometry/tools"
VERIFIERS = (
    "verify_cell_index_source",
    "verify_convex_sections_source",
    "verify_exact_leaf_source",
    "verify_section_source",
    "verify_separated_sections_source",
    "verify_source_work_source",
    "verify_strict_interior_source",
    "verify_vertex_distances_source",
)


def load_verifier(name):
    spec = importlib.util.spec_from_file_location(f"maintained_{name}", TOOLS / f"{name}.py")
    if spec is None or spec.loader is None:
        raise ValueError(f"Could not load source verifier {name}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class HistoricalGeometryVerifiers(unittest.TestCase):
    def test_maintained_verifiers_replay_their_pinned_section_tree(self):
        self.assertTrue(__debug__, "Geometry source verification requires Python assertions.")
        with patch.object(sys, "path", [str(TOOLS), *sys.path]):
            section = load_verifier("verify_section_source")
            windows_checkout = {
                "GIT_CONFIG_COUNT": "2",
                "GIT_CONFIG_KEY_0": "core.autocrlf",
                "GIT_CONFIG_VALUE_0": "true",
                "GIT_CONFIG_KEY_1": "core.eol",
                "GIT_CONFIG_VALUE_1": "crlf",
            }
            with patch.dict(os.environ, windows_checkout), section.historical_section_checkout() as (
                archived, environment
            ), patch.dict(os.environ, environment, clear=True):
                for name in VERIFIERS:
                    with self.subTest(verifier=name):
                        module = load_verifier(name)
                        output = io.StringIO()
                        with patch.multiple(module, CRATE=archived, REPO=archived.parents[1]):
                            with redirect_stdout(output):
                                module.verify()
                        self.assertIn("PASS_SOURCE_ONLY", output.getvalue())
