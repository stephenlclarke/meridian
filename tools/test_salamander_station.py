"""Exercise the selected gate revision and its full rounded inspection passage."""
import json
import runpy
import sys
import tomllib
import unittest
from copy import deepcopy
from fractions import Fraction
from unittest.mock import patch

import prepare_salamander_station as station
from prepare_salamander_station import FOLDER, ROOT, aperture_margin, definition


class SalamanderStationTests(unittest.TestCase):
    def test_preserves_each_original_corner_at_the_split_seams(self):
        source = tomllib.loads((ROOT/"assets/fleet/sh141/resource.toml").read_text())
        pkg = definition()
        self.assertEqual(pkg, json.loads((FOLDER/"SALAMANDER-STUDIO.json").read_bytes()))
        for original, level in (("design", "detail"), ("nativeDesign", "native")):
            mesh, output = source[original], pkg[level]
            for old, new in zip(mesh["faces"], output["triangles"], strict=True):
                self.assertEqual([mesh["vertices"][i] for i in old], [output["vertices"][i] for i in new])
                self.assertEqual(len({output["groups"][i] for i in new}), 1)

    def test_full_sweep_margin_detects_a_bridge_across_the_open_port(self):
        package = definition()
        self.assertEqual(aperture_margin(package), Fraction(49, 50))
        native = package["native"]
        native["groups"] = [native["groups"][0]] * len(native["groups"])
        self.assertLess(aperture_margin(package), 0)

    def test_split_refuses_a_face_entering_reserved_aperture(self):
        crossing = {"vertices": [[32, 0, 0], [34, 0, 0], [34, 1, 0]], "faces": [[0, 1, 2]]}
        with self.assertRaisesRegex(ValueError, "face enters the reserved aperture margin"):
            station.split_rings(crossing, 0)

    def test_changed_authored_entrance_or_native_revision_refuses(self):
        actual = station.checked_inputs(FOLDER/"SOURCE.json")
        for key, message in (("entrance", "Changed source station entrance"),
                             ("native", "Changed original native revisions")):
            with self.subTest(key=key):
                receipt, source, archive, scale, notice = deepcopy(actual)
                if key == "entrance":
                    source["nativeDocking"]["tunnelDepth"] -= 1
                else:
                    source["nativeDesign"]["faces"].pop()
                with patch.object(station, "checked_inputs", return_value=(receipt, source, archive, scale, notice)):
                    with self.assertRaisesRegex(ValueError, message):
                        station.definition()

    def test_definition_refuses_support_partition_that_bridges_the_port(self):
        original = station.split_rings

        def merged_native(model, start):
            mesh, end = original(model, start)
            if start:
                mesh["groups"] = [start] * len(mesh["groups"])
            return mesh, end

        with patch.object(station, "split_rings", side_effect=merged_native):
            with self.assertRaisesRegex(ValueError, "Rounded station supports reduce the source passage"):
                station.definition()

    def test_documented_cli_checks_exact_committed_package(self):
        with patch.object(sys, "argv", [station.__file__, "--check"]):
            runpy.run_path(station.__file__, run_name="__main__")
