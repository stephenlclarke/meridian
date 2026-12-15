"""Exercise the shared stock catalogue producer with original station/platform inputs."""
from copy import deepcopy
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

import catalogue_artwork as artwork


CONSUMERS = (
    ("sh156-lion-bastion", Fraction(90000, 1699), 4072, 904),
    ("sh161-wolf-citadel", Fraction(1000000, 22443), 2052, 788),
)


class CatalogueArtworkTests(unittest.TestCase):
    def test_lion_and_wolf_replay_both_original_meshes_and_calibrated_scale(self):
        for folder, scale, detailed, native in CONSUMERS:
            with self.subTest(hull=folder):
                manifest = artwork.ROOT / "integration" / folder / "SOURCE.json"
                expected = manifest.with_name("ORIGINAL-INSPECTION.json").read_bytes()
                package = artwork.archive_definition(manifest)
                self.assertEqual(package, json.loads(expected))
                self.assertEqual(package["metresPerUnit"], float(scale))
                self.assertEqual(len(package["detail"]["triangles"]), detailed)
                self.assertEqual(len(package["native"]["triangles"]), native)
                with patch.object(sys, "argv", [artwork.__file__, str(manifest), "--check"]):
                    runpy.run_path(artwork.__file__, run_name="__main__")
                with tempfile.TemporaryDirectory() as temporary:
                    output = Path(temporary) / "ORIGINAL-INSPECTION.json"
                    artwork.persist(package, output, False)
                    self.assertEqual(output.read_bytes(), expected)
                    artwork.persist(package, output, True)
                    output.write_bytes(b"{}")
                    with self.assertRaisesRegex(ValueError, "Changed stock package"):
                        artwork.persist(package, output, True)
                    self.assertEqual(output.read_bytes(), b"{}")

    def test_authenticated_registration_and_calibration_refuse_independent_changes(self):
        manifest = artwork.ROOT / "integration/sh156-lion-bastion/SOURCE.json"
        original = json.loads(manifest.read_bytes())
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            folder = root / "assets/fleet/sh156"
            shutil.copytree(artwork.ROOT / "assets/fleet/sh156", folder)
            selected = root / "SOURCE.json"
            with patch.object(artwork, "ROOT", root):
                for field, value, message in (("id", "SHx56", "Invalid original catalogue identity"),
                                               ("name", "Changed name", "Original registration differs")):
                    with self.subTest(field=field):
                        receipt = {**original, field: value}
                        selected.write_text(json.dumps(receipt))
                        with self.assertRaisesRegex(ValueError, message):
                            artwork.checked_inputs(selected)
                selected.write_text(json.dumps(original))
                engineering = folder / "engineering.json"
                initial = engineering.read_bytes()
                altered = json.loads(initial)
                altered["metresPerSourceUnit"] += 1
                raw = json.dumps(altered).encode()
                engineering.write_bytes(raw)
                with self.assertRaisesRegex(ValueError, "Changed SH156 input engineering.json"):
                    artwork.checked_inputs(selected)
                receipt = deepcopy(original)
                receipt["inputs"]["engineering.json"]["sha256"] = hashlib.sha256(raw).hexdigest()
                selected.write_text(json.dumps(receipt))
                with self.assertRaisesRegex(ValueError, "Calibration does not match this geometry"):
                    artwork.checked_inputs(selected)
                engineering.write_bytes(initial)
                native = folder / "native-export.json"
                altered = json.loads(native.read_bytes())
                altered["nativeDesign"]["vertices"][0][0] += 1
                raw = json.dumps(altered).encode()
                native.write_bytes(raw)
                receipt = deepcopy(original)
                receipt["inputs"]["native-export.json"]["sha256"] = hashlib.sha256(raw).hexdigest()
                selected.write_text(json.dumps(receipt))
                with self.assertRaisesRegex(ValueError, "Selected native geometry differs"):
                    artwork.archive_definition(selected)

    def test_shared_visual_definition_refuses_palette_or_licence_mismatch(self):
        manifest = artwork.ROOT / "integration/sh161-wolf-citadel/SOURCE.json"
        actual = artwork.checked_inputs(manifest)
        for field, message in (("palette", "Detailed and native palettes disagree"),
                               ("licence", "Missing original artwork licence")):
            with self.subTest(field=field):
                receipt, source, archive, scale, notice = deepcopy(actual)
                if field == "palette":
                    source["nativeDesign"]["materials"][0]["name"] = "Changed palette"
                else:
                    source["nativeDesign"]["appearanceLicense"] = "Other"
                detail, start = artwork.component_mesh(source["design"], 0)
                native, _ = artwork.component_mesh(source["nativeDesign"], start)
                with self.assertRaisesRegex(ValueError, message):
                    artwork.visual_definition(receipt, source, archive, scale, notice, detail, native)
