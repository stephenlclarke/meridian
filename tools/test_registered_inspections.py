"""Check stock packages against the registered source meshes and their inspection boundary."""
import hashlib
import json
import unittest

from prepare_registered_inspection import ROOT, definition


class RegisteredInspectionTests(unittest.TestCase):
    def check_package(self, receipt_path, identity, name, detail_faces, native_faces):
        path = ROOT / receipt_path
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
        self.assertEqual(hashlib.sha256(raw).hexdigest(), receipt["archivedNativeSHA256"])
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
