"""Replay the stock Mule package and check its authenticated source boundaries."""
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

import prepare_mule_studio as producer


class MuleStudioTests(unittest.TestCase):
    def test_committed_package_passes_cli_check(self):
        script = producer.ROOT / "tools/prepare_mule_studio.py"
        with patch.object(sys, "argv", [str(script), "--check"]):
            runpy.run_path(str(script), run_name="__main__")

    def test_cli_rejects_a_stale_package_and_replays_exact_bytes(self):
        expected = producer.OUTPUT.read_bytes()
        scratch = Path(self.enterContext(tempfile.TemporaryDirectory()))
        output = scratch / producer.OUTPUT.name
        stale = expected + b"\n"
        output.write_bytes(stale)

        with patch.object(producer, "OUTPUT", output):
            with patch.object(sys, "argv", ["prepare_mule_studio.py", "--check"]):
                with self.assertRaisesRegex(ValueError, "Changed Mule stock inspection package"):
                    producer.main()
            self.assertEqual(output.read_bytes(), stale)
            with patch.object(sys, "argv", ["prepare_mule_studio.py"]):
                producer.main()
        self.assertEqual(output.read_bytes(), expected)


class MuleStudioSourceTests(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.manifest = json.loads((producer.ART / "MANIFEST.json").read_bytes())
        for name in (
            "MANIFEST.json", "resource.toml", "original-design.toml", "physical.json",
            "source-piece-membership.bin", "LICENSE",
        ):
            (self.scratch / name).write_bytes((producer.ART / name).read_bytes())
        self.enterContext(patch.object(producer, "ART", self.scratch))

    def replace_authenticated_fixture(self, name, data):
        (self.scratch / name).write_bytes(data)
        self.manifest["files"][name]["sha256"] = hashlib.sha256(data).hexdigest()
        manifest_data = json.dumps(self.manifest).encode()
        (self.scratch / "MANIFEST.json").write_bytes(manifest_data)
        self.enterContext(patch.object(producer, "MANIFEST_SHA256", hashlib.sha256(manifest_data).hexdigest()))

    def test_changed_manifest_and_changed_source_are_rejected(self):
        for name in ("MANIFEST.json", "resource.toml"):
            with self.subTest(name=name):
                path = self.scratch / name
                original = path.read_bytes()
                path.write_bytes(original + b"\n")
                with self.assertRaisesRegex(ValueError, f"Changed Mule source: {name}"):
                    producer.definition()
                path.write_bytes(original)

    def test_pinned_artwork_must_agree_with_registration(self):
        name = "original-design.toml"
        data = (self.scratch / name).read_bytes()
        self.assertIn(b"emissive = false", data)
        self.replace_authenticated_fixture(name, data.replace(b"emissive = false", b"emissive = true", 1))
        with self.assertRaisesRegex(ValueError, "Mule registration and artwork disagree"):
            producer.definition()

    def test_pinned_membership_must_cover_both_meshes(self):
        name = "source-piece-membership.bin"
        data = (self.scratch / name).read_bytes()
        self.replace_authenticated_fixture(name, data[:-1])
        with self.assertRaisesRegex(ValueError, "Mule membership does not cover both meshes"):
            producer.definition()

    def test_calibration_accepts_an_equivalent_ratio(self):
        name = "physical.json"
        data = json.loads((self.scratch / name).read_bytes())
        scale = Fraction(data["metresPerSourceUnitExact"])
        data["metresPerSourceUnitExact"] = f"{2 * scale.numerator}/{2 * scale.denominator}"
        self.replace_authenticated_fixture(name, json.dumps(data).encode())
        self.assertEqual(producer.definition()["provenance"]["metresPerUnitExact"], str(scale))

    def test_calibration_rejects_an_unequal_ratio_with_the_same_float(self):
        name = "physical.json"
        data = json.loads((self.scratch / name).read_bytes())
        scale = Fraction(data["metresPerSourceUnitExact"])
        different = scale + Fraction(1, 10 ** 100)
        self.assertEqual(float(different), float(scale))
        data["metresPerSourceUnitExact"] = str(different)
        self.replace_authenticated_fixture(name, json.dumps(data).encode())
        with self.assertRaisesRegex(ValueError, "Mule calibration differs from its source budget"):
            producer.definition()
