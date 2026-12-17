"""Check immutable SH018 meshes, material inputs and independent controls."""
import contextlib
import hashlib
from io import StringIO
import json
from math import hypot, sqrt
from pathlib import Path
import runpy
import shutil
import struct
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

import measure_onager_air as air
import prepare_onager_geometry as onager
import prepare_onager_studio as studio
import verify_onager_geometry as proof
from hull_contact_geometry import inside_y, lip_intersection, separating_planes
from measure_goshawk_surface_fit import integer_source
from vulture_mk_i_exact_fit import squared_distance


class TestOnagerSources(unittest.TestCase):
    def test_packaging_reproduces_both_metre_meshes(self):
        for name, data in onager.prepare(onager.ASSETS).items():
            with self.subTest(name=name):
                self.assertEqual((onager.ASSETS / name).read_bytes(), data)
        manifest = json.loads((onager.ASSETS / 'SOURCE-GEOMETRY.json').read_bytes())
        self.assertEqual(manifest['metresPerSourceUnit'], 1)
        self.assertEqual((manifest['native']['faces'], manifest['native']['faceLimit']), (236, 512))

    def test_studio_rebuild_preserves_each_original_group_and_native_material(self):
        expected = studio.OUTPUT.read_bytes()
        original = tomllib.loads((onager.ASSETS / 'resource.toml').read_text())
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'onager.json'
            with mock.patch.object(studio, 'OUTPUT', output):
                studio.main([])
                self.assertEqual(output.read_bytes(), expected)
                studio.main(['--check'])
                output.write_bytes(b'stale')
                with self.assertRaisesRegex(ValueError, 'Changed Onager Studio package'):
                    studio.main(['--check'])
                self.assertEqual(output.read_bytes(), b'stale')
        package = json.loads(expected)
        captured = bytes(package['detail']['groups'] + package['native']['groups'])
        self.assertEqual(captured, (onager.ASSETS / 'source-piece-membership.bin').read_bytes())
        self.assertEqual(package['nativeFaceMaterials'], original['nativeDesign']['faceMaterials'])
        self.assertEqual({item['name'] for item in package['clearances']},
                         set(proof.verify()['clearanceMillimetres']))
        self.assertIsNone(package['engineering'])

    def test_each_original_normal_material_uv_and_shared_map(self):
        source = tomllib.loads((onager.ASSETS / 'resource.toml').read_text())
        shared = json.loads((proof.INTEGRATION / 'CRITERIA.json').read_bytes())['originalTextures']
        for model_name, file, face_count, counts in (
            ('design', 'visual.bin', 3864, [316, 1472, 860, 1216]),
            ('nativeDesign', 'native-visual.bin', 236, [44, 152, 24, 16]),
        ):
            with self.subTest(mesh=model_name):
                self.check_visual(source[model_name], file, face_count, counts, shared)

    def check_visual(self, mesh, file, face_count, counts, shared):
        visual = (onager.ASSETS / file).read_bytes()
        self.assertEqual(struct.unpack_from('<8sII', visual), (b'ONAGVIZ1', 3 * face_count, 56))
        corners = iter(struct.iter_unpack('<12fII', visual[16:]))
        uses = [0, 0, 0, 0]
        for face, material_id, mapping in zip(mesh['faces'], mesh['faceMaterials'], mesh['faceTextures'], strict=True):
            a, b, c = [mesh['vertices'][i] for i in face]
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
                self.assertEqual(raw[12:], (slot if slot >= 0 else 0xffff_ffff, int(material['emissive'])))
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
            folder = Path(temp) / 'sh018'
            shutil.copytree(onager.ASSETS, folder)
            args = [onager.__file__, '--assets', str(folder)]
            with mock.patch.object(sys, 'argv', args):
                runpy.run_path(onager.__file__, run_name='__main__')
            with mock.patch.object(sys, 'argv', args + ['--check']):
                runpy.run_path(onager.__file__, run_name='__main__')
                (folder / 'native-visual.bin').write_bytes(b'changed')
                with self.assertRaisesRegex(ValueError, 'changed SH018 encoding'):
                    runpy.run_path(onager.__file__, run_name='__main__')
            shutil.copyfile(onager.ROOT / 'assets/fleet/sh010/resource.toml', folder / 'resource.toml')
            with self.assertRaisesRegex(ValueError, 'changed SH018 original'):
                onager.prepare(folder)

    def test_original_hatch_cockpit_and_motion_controls_replay(self):
        result = json.loads((proof.INTEGRATION / 'CONTACT-RESULT.json').read_bytes())
        self.assertEqual(json.loads(json.dumps(proof.verify())), result)
        self.assertEqual(list(result['clearanceMillimetres'].values()), [628, 628, 209, 138, 138, 4])
        self.assertEqual(result['alignedMillimetres'], 42618)
        self.assertEqual(result['offsetStartMillimetres'], 979)
        self.assertEqual(result['sourceLipWitness']['fraction'], .5)
        self.assertEqual(result['cockpitJoint']['sourceFaceHitCountsAboveBelow'], [[1, 1]] * 4)
        self.assertAlmostEqual(result['hatch']['innerControlGapMillimetres'], 19.0)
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
        for piece, reference in zip(measured['pieces'], expected['pieces'], strict=True):
            with self.subTest(piece=reference['piece']):
                self.assertEqual(piece['piece'], reference['piece'])
                self.assertEqual(piece['exposedSamples'], reference['exposedSamples'])
                comparisons = piece['sourceComparisons']
                self.assertEqual(list(comparisons), list(reference['sourceComparisons']))
                for lod, fit in comparisons.items():
                    pinned = reference['sourceComparisons'][lod]
                    self.assertEqual(fit['fullPieceSurfaceUpperMillimetres'],
                                     pinned['fullPieceSurfaceUpperMillimetres'])
                    self.assertAlmostEqual(fit['largestExposedSample']['metres'],
                                           pinned['largestExposedSample']['metres'], delta=1e-12)

    def test_original_difference_driver_certifies_the_same_separation(self):
        expected = json.loads((proof.INTEGRATION / 'ORIGINAL-DIFFERENCE.json').read_bytes())
        measured = json.loads(self.fit_report('--difference'))
        vertices, _, _, meshes = air.load()
        exact, scale, triangles = integer_source(vertices, meshes)
        details = range(onager.DETAIL[0])
        natives = range(details.stop, details.stop + onager.NATIVE[0])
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
        for kind, low, upper in (('detailed', 268, 276), ('native', 1178, 1184)):
            self.assertEqual(summary[kind]['largestSample']['certifiedLowerMillimetres'], low)
            self.assertEqual(summary[kind]['fullUpperMillimetres'], upper)
