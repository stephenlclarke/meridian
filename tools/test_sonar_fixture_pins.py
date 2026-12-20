"""Require byte pins for archived geometry excluded from Sonar."""
from hashlib import sha256
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
GEOMETRY = "crates/meridian-geometry/fixtures/"


def excluded_archives(configuration):
    for line in configuration.splitlines():
        pattern = line.strip().removesuffix("\\").rstrip(",")
        if pattern.startswith(GEOMETRY) and pattern.endswith(("/before-*.rs", "/compiled-*-control.rs")):
            yield pattern
        if pattern.startswith("assets/fleet/"):
            yield pattern


def pin_for(path, manifests):
    if path.name in ("MANIFEST.json", "FROZEN.json"):
        raise ValueError(f"Archived fixture cannot pin itself: {path}")
    if path.is_relative_to(ROOT / "assets/fleet"):
        manifest, section = path.with_name("MANIFEST.json"), "legacyInputs"
    else:
        manifest, section = path.with_name("FROZEN.json"), "files"
    if manifest not in manifests:
        manifests[manifest] = json.loads(manifest.read_bytes())
    return manifests[manifest][section][path.name]


class SonarFixturePins(unittest.TestCase):
    def test_all_excluded_archives_match_their_source_pins(self):
        manifests = {}
        paths = set()
        configuration = (ROOT / "sonar-project.properties").read_text()
        for pattern in excluded_archives(configuration):
            matches = list(ROOT.glob(pattern))
            self.assertTrue(matches, pattern)
            paths.update(matches)
        self.assertTrue(paths, "Expected archived geometry in the Sonar scope")
        for path in sorted(paths):
            with self.subTest(path=path.relative_to(ROOT)):
                expected = pin_for(path, manifests)
                data = path.read_bytes()
                self.assertEqual(len(data), expected["bytes"])
                self.assertEqual(sha256(data).hexdigest(), expected["sha256"])
