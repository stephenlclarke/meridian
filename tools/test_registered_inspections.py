"""Check stock packages against the registered source meshes and their inspection boundary."""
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
