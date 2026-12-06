"""Check stock packages against the registered source meshes and their inspection boundary."""
from contextlib import chdir
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys
import tempfile
import unittest
from unittest.mock import patch

import prepare_registered_inspection as producer
from prepare_registered_inspection import ROOT, definition

ASSAULT_RECEIPT = Path("integration/sh002-gyrfalcon-assault/SOURCE.json")
ASSAULT_RESOURCE = Path("assets/fleet/sh002/resource.toml")


class RegisteredInspectionTests(unittest.TestCase):
    def check_package(self, receipt_path, identity, name, detail_faces, native_faces):
        path = ROOT / receipt_path
        self.assertEqual(producer.checked_receipt(path), (identity, path))
        receipt = json.loads(path.read_bytes())
        package = definition(receipt)
        encoded = (json.dumps(package, separators=(",", ":"), allow_nan=False) + "\n").encode()
        self.assertEqual(encoded, path.with_name(identity + "-STUDIO.json").read_bytes())
        self.assertEqual((package["id"], package["name"]), (identity, name))
        self.assertEqual((package["schema"], package["flight"]["maxSpeed"], package["engineering"]),
                         (2, None, None))
        self.assertEqual(len(package["detail"]["triangles"]), detail_faces)
        self.assertEqual(len(package["native"]["triangles"]), native_faces)

    def test_gyrfalcon_assault_registered_meshes(self):
        self.check_package(
            "integration/sh002-gyrfalcon-assault/SOURCE.json",
            "SH002", "Gyrfalcon Assault", 4600, 340,
        )

    def test_gyrfalcon_command_registered_meshes(self):
        self.check_package(
            "integration/sh003-gyrfalcon-command/SOURCE.json",
            "SH003", "Gyrfalcon Command", 7480, 364,
        )

    def test_gyrfalcon_patrol_registered_meshes(self):
        self.check_package(
            "integration/sh004-gyrfalcon-patrol/SOURCE.json",
            "SH004", "Gyrfalcon Patrol", 3640, 252,
        )

    def test_bison_registered_meshes(self):
        self.check_package(
            "integration/sh005-bison/SOURCE.json",
            "SH005", "Bison", 2212, 492,
        )

    def test_bison_retains_the_earlier_native_archive(self):
        self.check_earlier_native_archive("SH005", "integration/sh005-bison/SOURCE.json", 876)

    def check_earlier_native_archive(self, identity, receipt_path, faces):
        receipt = json.loads((ROOT / receipt_path).read_bytes())
        raw = (ROOT / "assets/fleet" / identity.lower() / "archived-native.json").read_bytes()
        self.assertEqual(sha256(raw).hexdigest(), receipt["archivedNativeSHA256"])
        self.assertFalse(receipt["registeredNativeMatchesOriginalArchive"])
        archive = json.loads(raw)
        self.assertEqual(archive["id"], identity)
        self.assertEqual(len(archive["nativeDesign"]["faces"]), faces)

    def test_bison_mk_ii_registered_meshes(self):
        self.check_package(
            "integration/sh006-bison-mk-ii/SOURCE.json",
            "SH006", "Bison Mk II", 2212, 492,
        )

    def test_bison_mk_ii_retains_the_earlier_native_archive(self):
        self.check_earlier_native_archive("SH006", "integration/sh006-bison-mk-ii/SOURCE.json", 876)

    def test_impala_voyager_registered_meshes(self):
        self.check_package(
            "integration/sh007-impala-voyager/SOURCE.json",
            "SH007", "Impala Voyager", 5044, 264,
        )

    def test_goshawk_scout_registered_meshes(self):
        self.check_package(
            "integration/sh011-goshawk-scout/SOURCE.json",
            "SH011", "Goshawk Scout", 3532, 1012,
        )

    def test_peregrine_mk_iv_registered_meshes(self):
        self.check_package(
            "integration/sh024-peregrine-mk-iv/SOURCE.json",
            "SH024", "Peregrine Mk IV", 3484, 964,
        )

    def test_lion_citadel_registered_meshes(self):
        self.check_package(
            "integration/sh028-lion-citadel/SOURCE.json",
            "SH028", "Lion Citadel", 10056, 488,
        )

    def test_lion_citadel_retains_the_earlier_native_archive(self):
        self.check_earlier_native_archive("SH028", "integration/sh028-lion-citadel/SOURCE.json", 2408)

    def test_frog_station_registered_meshes(self):
        self.check_package(
            "integration/sh034-frog-station/SOURCE.json",
            "SH034", "Frog Station", 6328, 512,
        )

    def test_frog_station_retains_the_earlier_native_archive(self):
        self.check_earlier_native_archive("SH034", "integration/sh034-frog-station/SOURCE.json", 1624)

    def test_dhole_haven_registered_meshes(self):
        self.check_package(
            "integration/sh102-dhole-haven/SOURCE.json",
            "SH102", "Dhole Haven", 6336, 512,
        )

    def test_dhole_haven_retains_the_earlier_native_archive(self):
        self.check_earlier_native_archive("SH102", "integration/sh102-dhole-haven/SOURCE.json", 1624)

    def test_documented_relative_check(self):
        script = ROOT / "tools/prepare_registered_inspection.py"
        with chdir(ROOT), patch.object(sys, "argv", [str(script), str(ASSAULT_RECEIPT), "--check"]):
            runpy.run_path(str(script), run_name="__main__")

    def test_cli_refuses_another_producers_bundled_receipt(self):
        unrelated = ROOT / "integration/sh161-wolf-citadel/SOURCE.json"
        self.assertTrue(unrelated.is_file())
        with self.assertRaisesRegex(ValueError, "registered with this producer"):
            producer.main([str(unrelated), "--check"])


class RegisteredInspectionBoundaryTests(unittest.TestCase):
    def setUp(self):
        scratch = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.checkout = scratch / "checkout"
        self.outside = scratch / "outside"
        self.outside.mkdir()
        self.receipt = self.checkout / ASSAULT_RECEIPT
        self.resource = self.checkout / ASSAULT_RESOURCE
        for path in (ASSAULT_RECEIPT, ASSAULT_RESOURCE):
            destination = self.checkout / path
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes((ROOT / path).read_bytes())
        self.output = self.receipt.with_name("SH002-STUDIO.json")
        self.source_receipt = json.loads(self.receipt.read_bytes())
        self.enterContext(patch.object(producer, "ROOT", self.checkout))

    def symlink(self, link, target, *, directory=False):
        try:
            link.symlink_to(target, target_is_directory=directory)
        except (NotImplementedError, OSError) as error:
            self.skipTest(f"This host cannot create test symlinks: {error}")

    def test_cli_rejects_unbundled_or_noncanonical_receipts(self):
        outside_receipt = self.outside / self.receipt.name
        outside_receipt.write_bytes(self.receipt.read_bytes())
        wrong_folder = self.checkout / "integration/arbitrary"
        wrong_folder.mkdir()
        alternate_folder = self.receipt.parent.with_name("sh002-alternate-assault")
        alternate_folder.mkdir()
        alternate_receipt = alternate_folder / self.receipt.name
        alternate_receipt.write_bytes(self.receipt.read_bytes())
        for receipt, message in (
            (outside_receipt, "Choose a stock SOURCE.json"),
            (wrong_folder / "SOURCE.json", "Choose a stock SOURCE.json"),
            (alternate_receipt, "registered with this producer"),
            (self.receipt.with_name("local.json"), "Choose a stock SOURCE.json"),
            (self.receipt.parent / ".." / self.receipt.parent.name / self.receipt.name, "parent components"),
        ):
            with self.subTest(receipt=receipt):
                with self.assertRaisesRegex(ValueError, message):
                    producer.main([str(receipt)])
        self.assertEqual(list(self.outside.iterdir()), [outside_receipt])
        self.assertFalse(self.output.exists())

    def test_cli_rejects_missing_receipt_and_crossed_receipt_identity(self):
        saved = self.receipt.read_bytes()
        self.receipt.unlink()
        with self.assertRaisesRegex(ValueError, "Choose a stock SOURCE.json"):
            producer.main([str(self.receipt)])
        self.receipt.write_bytes(saved.replace(b'"SH002"', b'"SH003"', 1))
        with self.assertRaisesRegex(ValueError, "Receipt identity differs"):
            producer.main([str(self.receipt)])
        self.assertFalse(self.output.exists())

    def test_cli_rejects_redirected_receipt_and_directory(self):
        external = self.outside / self.receipt.name
        external.write_bytes(self.receipt.read_bytes())
        self.receipt.unlink()
        self.symlink(self.receipt, external)
        with self.assertRaisesRegex(ValueError, "without redirects"):
            producer.main([str(self.receipt)])

        redirected = self.receipt.parent.with_name("sh003-gyrfalcon-command")
        self.symlink(redirected, self.outside, directory=True)
        with self.assertRaisesRegex(ValueError, "directory is missing or redirects"):
            producer.main([str(redirected / self.receipt.name)])

    def test_cli_rejects_redirected_output_for_check_and_write(self):
        target = self.outside / self.output.name
        sentinel = b"retain external bytes"
        target.write_bytes(sentinel)
        self.symlink(self.output, target)
        for flags in ([], ["--check"]):
            with self.subTest(flags=flags):
                with self.assertRaisesRegex(ValueError, "without redirects"):
                    producer.main([str(self.receipt), *flags])
        self.assertEqual(target.read_bytes(), sentinel)
        self.assertTrue(self.output.is_symlink())

    def assert_cli_refuses_source_redirect(self, message):
        committed = (ROOT / ASSAULT_RECEIPT).with_name(self.output.name).read_bytes()
        self.output.write_bytes(committed)
        for flags in ([], ["--check"]):
            with self.subTest(flags=flags):
                with self.assertRaisesRegex(ValueError, message):
                    producer.main([str(self.receipt), *flags])
        self.assertEqual(self.output.read_bytes(), committed)

    def test_cli_refuses_redirected_source_file_in_both_modes(self):
        external = self.outside / self.resource.name
        external.write_bytes(self.resource.read_bytes())
        self.resource.unlink()
        self.symlink(self.resource, external)
        self.assert_cli_refuses_source_redirect("without redirects")

    def test_cli_refuses_redirected_source_directory_in_both_modes(self):
        external = self.outside / self.resource.parent.name
        external.mkdir()
        (external / self.resource.name).write_bytes(self.resource.read_bytes())
        self.resource.unlink()
        self.resource.parent.rmdir()
        self.symlink(self.resource.parent, external, directory=True)
        self.assert_cli_refuses_source_redirect("directory is missing or redirects")

    def test_cli_rejects_stale_output_and_writes_the_original_package(self):
        stale = b"stale inspection package"
        self.output.write_bytes(stale)
        with self.assertRaisesRegex(ValueError, "Changed registered inspection package"):
            producer.main([str(self.receipt), "--check"])
        self.assertEqual(self.output.read_bytes(), stale)
        producer.main([str(self.receipt)])
        committed = (ROOT / ASSAULT_RECEIPT).with_name(self.output.name)
        self.assertEqual(self.output.read_bytes(), committed.read_bytes())
        producer.main([str(self.receipt), "--check"])

    def test_definition_refuses_invalid_identity_and_resource_pin(self):
        with self.assertRaisesRegex(ValueError, "Invalid original catalogue ID"):
            definition({**self.source_receipt, "id": "../sh002"})
        self.resource.write_bytes(self.resource.read_bytes() + b"\n")
        with self.assertRaisesRegex(ValueError, "Changed registered ship resource"):
            definition(self.source_receipt)

    def test_definition_checks_pinned_resource_identity_palette_and_licence(self):
        original = self.resource.read_bytes()
        detail, native_section, native = original.partition(b"\n[nativeDesign]\n")
        self.assertTrue(native_section)
        cases = (
            (original.replace(b'id = "SH002"', b'id = "SH003"', 1), "Crossed catalogue identity"),
            (detail + native_section + native.replace(b'"emissive" = false', b'"emissive" = true', 1),
             "Original palettes differ"),
            (original.replace(b'appearanceLicense = "MIT"', b'appearanceLicense = "unlicensed"', 1),
             "Original artwork licence differs"),
        )
        for modified, message in cases:
            with self.subTest(message=message):
                self.assertNotEqual(modified, original)
                self.resource.write_bytes(modified)
                receipt = {**self.source_receipt, "resourceSHA256": sha256(modified).hexdigest()}
                with self.assertRaisesRegex(ValueError, message):
                    definition(receipt)
