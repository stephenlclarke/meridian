"""Check immutable SH020 meshes, material inputs and independent controls."""
import contextlib
import hashlib
from io import StringIO
import json
from math import hypot, sqrt
from pathlib import Path
import platform
import runpy
import shutil
import struct
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

import measure_crow_prototype_air as air
import prepare_crow_prototype_geometry as crow_prototype
import verify_crow_prototype_geometry as proof
from hull_contact_geometry import inside_y, lip_intersection, separating_planes
from measure_goshawk_surface_fit import integer_source
from vulture_mk_i_exact_fit import squared_distance


class TestCrowPrototypeSources(unittest.TestCase):
    def test_packaging_reproduces_both_metre_meshes(self):
        for name, data in crow_prototype.prepare(crow_prototype.FOLDER).items():
            with self.subTest(name=name):
                self.assertEqual((crow_prototype.FOLDER / name).read_bytes(), data)
        manifest = json.loads((crow_prototype.FOLDER / 'SOURCE-GEOMETRY.json').read_bytes())
        self.assertEqual(manifest['metresPerSourceUnit'], '20000/2533')
        self.assertEqual((manifest['native']['faces'], manifest['native']['faceLimit']), (952, 512))

    def test_each_original_normal_material_uv_and_shared_map(self):
        source = tomllib.loads((crow_prototype.FOLDER / 'resource.toml').read_text())
        shared = json.loads((proof.INTEGRATION / 'CRITERIA.json').read_bytes())['originalTextures']
        for model_name, file, face_count, counts in (
            ('design', 'visual.bin', 3472, [1356, 0, 2116]),
            ('nativeDesign', 'native-visual.bin', 952, [564, 0, 388]),
        ):
            with self.subTest(mesh=model_name):
                self.check_visual(source[model_name], file, face_count, counts, shared)

    def check_visual(self, mesh, file, face_count, counts, shared):
        visual = (crow_prototype.FOLDER / file).read_bytes()
        self.assertEqual(struct.unpack_from('<8sII', visual), (b'CROWVIZ1', 3 * face_count, 56))
        corners = iter(struct.iter_unpack('<12fII', visual[16:]))
        uses = [0, 0, 0]
        for face, material_id, mapping in zip(mesh['faces'], mesh['faceMaterials'], mesh['faceTextures'], strict=True):
            a, b, c = [tuple(q * float(crow_prototype.SCALE) for q in mesh['vertices'][i]) for i in face]
            ab = [q - p for p, q in zip(a, b, strict=True)]
            ac = [q - p for p, q in zip(a, c, strict=True)]
            cross = [ab[j] * ac[k] - ab[k] * ac[j] for j, k in ((1, 2), (2, 0), (0, 1))]
            normal = [v / hypot(*cross) for v in cross]
            material = mesh['materials'][material_id]
            tint = [(material['colour'] >> shift & 255) / 255 for shift in (24, 16, 8, 0)]
            slot = mapping['texture']
            for coords, uv in zip((a, b, c), mapping['uv'], strict=True):
                raw = next(corners)
                expected = struct.unpack('<12f', struct.pack('<12f', *coords, *normal, *tint, *uv))
                self.assertEqual(raw[:12], expected)
                self.assertEqual(raw[12:], (slot, int(material['emissive'])))
            uses[slot] += 1
        self.assertEqual(uses, counts)
        self.assertIsNone(next(corners, None))
        self.assertEqual({Path(path).stem for path in shared},
                         {asset['asset'] for asset in mesh['textures']})
        for name, expected in shared.items():
            raw = (proof.ROOT / name).read_bytes()
            self.assertEqual(len(raw), expected['bytes'])
            self.assertEqual(hashlib.sha256(raw).hexdigest(), expected['sha256'])

    def test_cli_refuses_changed_streams_and_wrong_original_hull(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp) / 'sh020'
            shutil.copytree(crow_prototype.FOLDER, folder)
            args = [crow_prototype.__file__, '--assets', str(folder)]
            with mock.patch.object(sys, 'argv', args):
                runpy.run_path(crow_prototype.__file__, run_name='__main__')
            with mock.patch.object(sys, 'argv', args + ['--check']):
                runpy.run_path(crow_prototype.__file__, run_name='__main__')
                (folder / 'native-visual.bin').write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError, 'changed SH020 encoding'):
                    runpy.run_path(crow_prototype.__file__, run_name='__main__')
            shutil.copyfile(crow_prototype.ROOT / 'assets/fleet/sh010/resource.toml', folder / 'resource.toml')
            with self.assertRaisesRegex(ValueError, 'changed SH020 original'):
                crow_prototype.prepare(folder)

    def test_source_partition_rejects_malformed_membership(self):
        with self.assertRaisesRegex(ValueError, 'duplicate vertex assignment'):
            crow_prototype.membership([(0, 1, 2)], [[0, 1, 2], [1]], 3)
        with self.assertRaisesRegex(ValueError, 'crosses a support'):
            crow_prototype.membership([(0, 1, 2)], [[0, 1], [2]], 3)
        with self.assertRaisesRegex(ValueError, 'source vertex missing'):
            crow_prototype.membership([(0, 1, 2)], [[0, 1]], 3)

    def test_fork_cockpit_and_station_controls_replay(self):
        result = json.loads((proof.INTEGRATION / 'CONTACT-RESULT.json').read_bytes())
        self.assertEqual(json.loads(json.dumps(proof.verify())), result)
        self.assertEqual(list(result['clearanceMillimetres'].values()), [1793, 1206, 1018, 1018])
        self.assertEqual(result['alignedMillimetres'], 45437)
        self.assertEqual(result['offsetStartMillimetres'], 978)
        self.assertAlmostEqual(result['sourceLipWitness']['fraction'], .5, places=14)
        self.assertEqual([joint['sourceFaceHitCountsAboveBelow'] for joint in result['cockpitJoints']], [[[1, 1]] * 4] * 2)
        with contextlib.redirect_stdout(StringIO()) as out:
            runpy.run_path(proof.__file__, run_name='__main__')
        self.assertEqual(json.loads(out.getvalue()), result)

    def test_controls_refuse_wrong_edges_and_missing_separation(self):
        lip = [(0, 0, 0), (4, 0, 0), (0, 4, 0)]
        with self.assertRaisesRegex(ValueError, 'no strict source lip crossing'):
            lip_intersection(lip, (0, 1, 0), 3, (1, -1))
        top = [[(0, 1, 0), (4, 1, 0), (0, 1, 4)]]
        with self.assertRaisesRegex(ValueError, 'parity ray hit a source edge'):
            inside_y((0, 0, 0), top)
        with self.assertRaisesRegex(ValueError, 'left the source volume'):
            inside_y((1, 0, 1), top)
        with self.assertRaisesRegex(ValueError, 'misses a separating plane'):
            separating_planes([[(0, 0, 0), (2, 0, 0)]], [(1, 0, 0)], [(1, 0, 0)])

    def fit_report(self, *arguments):
        output = StringIO()
        with mock.patch.object(sys, 'argv', [air.__file__, *arguments]), contextlib.redirect_stdout(output):
            air.main()
        return output.getvalue().encode()

    def test_fit_driver_retains_each_committed_surface_bound(self):
        expected = json.loads((proof.INTEGRATION / 'SURFACE-FIT.json').read_bytes())
        measured = json.loads(self.fit_report())
        self.assertEqual(measured['hull'], expected['hull'])
        self.assertEqual(measured['nominalPaddingMetres'], expected['nominalPaddingMetres'])
        # Nearest-point tie breaking can select an equally distant witness on another
        # platform. Check the measured distance and the independently certified bounds.
        self.assertEqual(list(measured['summary']), list(expected['summary']))
        for lod, summary in measured['summary'].items():
            reference = expected['summary'][lod]
            self.assertEqual(summary['fullUpperMillimetres'], reference['fullUpperMillimetres'])
            self.assertEqual(summary['largestSample']['certifiedLowerMillimetres'],
                             reference['largestSample']['certifiedLowerMillimetres'])
        expected_pieces = expected['pieces']
        platform_replays = {
            'linux': ('SURFACE-FIT-LINUX-X86_64.json',
                      'a447e2f0c55b9d4412f1fcf55bcd54734bdc260bb193584c7f775a580d3250de'),
            'win32': ('SURFACE-FIT-WINDOWS-X86_64.json',
                      'e87fdfb51cacc07461a41f6520c4dd39463cfe86717508bf1cefc494957173f5'),
        }
        if (platform.machine().lower() in {'amd64', 'x86_64'}
                and (replay := platform_replays.get(sys.platform)) is not None):
            # The pinned x86-64 builds resolve some exposure-boundary samples differently.
            # Keep the original certified hull bounds and check each platform's pieces.
            path, digest = replay
            replay_bytes = (proof.INTEGRATION / path).read_bytes()
            self.assertEqual(hashlib.sha256(replay_bytes).hexdigest(), digest)
            replay_pieces = json.loads(replay_bytes)['pieces']
            self.assertEqual([p['piece'] for p in replay_pieces],
                             [p['piece'] for p in expected_pieces])
            expected_pieces = replay_pieces
        for piece, reference in zip(measured['pieces'], expected_pieces, strict=True):
            with self.subTest(piece=reference['piece']):
                self.assertEqual(piece['piece'], reference['piece'])
                self.assertEqual(piece['exposedSamples'], reference['exposedSamples'])
                comparisons = piece['sourceComparisons']
                self.assertEqual(list(comparisons), list(reference['sourceComparisons']))
                for lod, fit in comparisons.items():
                    pinned = reference['sourceComparisons'][lod]
                    self.assertEqual(fit['fullPieceSurfaceUpperMillimetres'],
                                     pinned['fullPieceSurfaceUpperMillimetres'])
                    expected_sample = pinned['largestExposedSample']
                    actual_sample = fit['largestExposedSample']
                    if expected_sample is None:
                        self.assertIsNone(actual_sample)
                    else:
                        self.assertIsNotNone(actual_sample)
                        self.assertAlmostEqual(actual_sample['metres'],
                                               expected_sample['metres'], delta=1e-12)

    def test_original_difference_driver_certifies_the_same_separation(self):
        expected = json.loads((proof.INTEGRATION / 'ORIGINAL-DIFFERENCE.json').read_bytes())
        measured = json.loads(self.fit_report('--difference'))
        vertices, _, _, meshes = air.load()
        exact, scale, triangles = integer_source(vertices, meshes)
        details = range(crow_prototype.DETAIL[0])
        natives = range(details.stop, details.stop + crow_prototype.NATIVE[0])
        self.assertEqual(list(measured), list(expected))
        for lod, opposite in (('detailed', natives), ('native', details)):
            with self.subTest(lod=lod):
                row = measured[lod]
                reference = expected[lod]
                vertex, face = row['mandatoryOppositeSourceVertex'], row['nearestFace']
                self.assertIn(vertex, opposite)
                self.assertIn(face, range(len(triangles[lod])))
                self.assertEqual(row['strictLowerMillimetres'], reference['strictLowerMillimetres'])
                self.assertAlmostEqual(row['sampledMetres'], reference['sampledMetres'], delta=1e-12)
                # The reported face may vary at a tie. Check its distance with integer geometry.
                numerator, denominator = squared_distance(exact[vertex], triangles[lod][face])
                self.assertAlmostEqual(sqrt(numerator / denominator) / scale,
                                       row['sampledMetres'], delta=1e-12)

    def test_fit_contact_and_numerical_helper_pins(self):
        criteria = json.loads((proof.INTEGRATION / 'CRITERIA.json').read_bytes())
        replay = criteria['independentReplay']
        for name, expected in (replay['tools'] | replay['fixtures']).items():
            self.assertEqual(hashlib.sha256((proof.ROOT / name).read_bytes()).hexdigest(), expected)
        for name, expected in criteria['air']['reports'].items():
            self.assertEqual(hashlib.sha256((proof.INTEGRATION / name).read_bytes()).hexdigest(), expected)
        summary = json.loads((proof.INTEGRATION / 'SURFACE-FIT.json').read_bytes())['summary']
        for kind, low, upper in (('detailed', 626, 645), ('native', 914, 920)):
            self.assertEqual(summary[kind]['largestSample']['certifiedLowerMillimetres'], low)
            self.assertEqual(summary[kind]['fullUpperMillimetres'], upper)
