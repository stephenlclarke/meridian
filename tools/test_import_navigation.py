"""Navigation import identity and safe immutable Git extraction; no Rust execution."""
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('import_navigation', ROOT / 'tools/import_navigation.py')
IMPORTER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(IMPORTER)


class NavigationImportTests(unittest.TestCase):
    def test_unselected_bytes_refuse_before_conversion(self):
        with self.assertRaisesRegex(ValueError, 'hash mismatch'):
            IMPORTER.convert(b'foreign catalogue')

    def test_fixed_blob_extraction_uses_directory_as_cwd_without_diff_helpers(self):
        raw = b'isolated test input'
        with tempfile.TemporaryDirectory(prefix='--reference-objects-') as directory:
            repository = Path(directory).resolve()
            with patch.object(IMPORTER, 'SOURCE_SHA', hashlib.sha256(raw).hexdigest()):
                with patch.object(IMPORTER.subprocess, 'check_output', return_value=raw) as call:
                    self.assertEqual(IMPORTER.read_blob(repository), raw)
                    call.assert_called_once_with(
                        ['git', '--no-pager', 'show', '--no-ext-diff', '--no-textconv',
                         IMPORTER.REVISION + ':' + IMPORTER.SOURCE], cwd=repository,
                    )

    def test_invalid_directory_and_wrong_source_hash_refuse(self):
        with patch.object(IMPORTER.subprocess, 'check_output', return_value=b'foreign') as call:
            with self.assertRaisesRegex(ValueError, 'directory'):
                IMPORTER.read_blob(Path(__file__))
            call.assert_not_called()
            with self.assertRaisesRegex(ValueError, 'hash mismatch'):
                IMPORTER.read_blob(ROOT)

    def read_packaged_galaxy(self, manifest_name):
        manifest = json.loads((ROOT / 'assets/legacy' / manifest_name).read_text())
        raw = (ROOT / manifest['output']).read_bytes()
        self.assertEqual(manifest['sourceRevision'], IMPORTER.REVISION)
        self.assertEqual(manifest['sourceSHA256'], IMPORTER.SOURCE_SHA)
        self.assertEqual(manifest['outputSHA256'], hashlib.sha256(raw).hexdigest())
        self.assertEqual(manifest['outputBytes'], len(raw))
        self.assertTrue((ROOT / manifest['notice']).is_file())
        self.assertEqual(struct.unpack_from('<8sH', raw), (b'MNAV0001', 256))
        offset = 10
        rows = []
        for expected in range(256):
            identifier, x, y, length = struct.unpack_from('<HddB', raw, offset)
            offset += 19
            name = raw[offset:offset + length].decode()
            offset += length
            self.assertEqual(identifier, expected)
            rows.append((name, x, y))
        self.assertEqual(offset, len(raw))
        return manifest, rows

    def test_packaged_g01_bytes_hash_names_coordinates_and_notice_match(self):
        _, rows = self.read_packaged_galaxy('navigation-manifest.json')
        self.assertEqual(rows[7], ('Avenor', 52.4955, 51.0662))
        self.assertEqual(rows[185], ('Renas', 54.3368, 48.2497))

    def test_packaged_g02_matches_pinned_bytes_and_hollow_manifest_route(self):
        manifest, rows = self.read_packaged_galaxy('g02-navigation-manifest.json')
        self.assertEqual(manifest['galaxy'], 1)
        self.assertEqual(
            manifest['outputSHA256'],
            '6f9c58237f2d4d7defa95f674507537c95733bb14e25a3052112b67c65592f69',
        )
        self.assertEqual(rows[120], ('Narargan', 28.9949, 23.0154))
        self.assertEqual(rows[113], ('Garrivek', 29.7449, 24.7129))
        self.assertEqual(rows[27], ('Torenran', 28.0646, 21.378))
        self.assertEqual(rows[182], ('Haldator', 31.6581, 21.0572))
        self.assertEqual(rows[34], ('Durenran', 27.7887, 26.7368))
        route = [120, 113, 27, 182, 34, 182, 113, 27, 120]
        debits = [round(10 * math.dist(rows[a][1:], rows[b][1:])) for a, b in zip(route, route[1:])]
        self.assertEqual(debits, [19, 37, 36, 69, 69, 41, 37, 19])

    def test_each_galaxy_keeps_its_own_identity_and_original_world_names(self):
        _, first = self.read_packaged_galaxy('navigation-manifest.json')
        names = {row[0] for row in first}
        for galaxy in range(1, 8):
            with self.subTest(galaxy=galaxy):
                label = f'g{galaxy + 1:02d}'
                manifest, rows = self.read_packaged_galaxy(f'{label}-navigation-manifest.json')
                self.assertEqual(manifest['galaxy'], galaxy)
                self.assertEqual(manifest['output'], f'assets/legacy/{label}.navigation')
                local_names = {row[0] for row in rows}
                self.assertEqual(len(local_names), 256)
                self.assertTrue(names.isdisjoint(local_names))
                names.update(local_names)
        self.assertEqual(len(names), 2048)


if __name__ == '__main__':
    unittest.main()
