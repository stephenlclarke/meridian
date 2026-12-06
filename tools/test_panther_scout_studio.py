"""Independent source topology, variant identity and clearance witness checks."""

from contextlib import redirect_stdout
import hashlib
from io import BytesIO, StringIO, TextIOWrapper
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import measure_goshawk_surface_fit as fit
import prepare_panther_scout_studio as studio
from prepare_panther_scout_studio import ASSETS, FIXTURES, OUTPUT, authenticated, clearance_fixtures, definition
from prepare_stag_liner_geometry import encode_visual
from verify_panther_scout_station import OUTPUT_REPORT


class PantherScoutStudioTests(unittest.TestCase):
    def test_original_geometry_appearance_and_variant(self):
        source, _ = authenticated(ASSETS)
        package = definition()
        self.assertEqual(package, json.loads(OUTPUT.read_bytes()))
        self.assertEqual((package['id'], package['name']), ('SH033', 'Panther Scout'))
        self.assertIsNone(package['engineering'])
        self.assertEqual(package['metresPerUnit'], 1)
        self.assertEqual(package['roundingMetres'], .02)
        self.assertEqual(len(package['provenance']['groupNames']), 35)
        self.assertIn('scout-survey-spine', package['provenance']['groupNames'])
        self.assertNotIn('left-side-window', package['provenance']['groupNames'])
        for source_key, package_key, counts in [('design','detail',(2744,5212)), ('nativeDesign','native',(212,320))]:
            original, derived = source[source_key], package[package_key]
            self.assertEqual((len(derived['vertices']), len(derived['triangles'])), counts)
            for old_face, new_face in zip(original['faces'], derived['triangles'], strict=True):
                self.assertEqual([original['vertices'][i] for i in old_face], [derived['vertices'][i] for i in new_face])
                self.assertEqual(len({derived['groups'][i] for i in new_face}), 1)
        self.assertEqual(package['faceMaterials'], source['design']['faceMaterials'])
        self.assertEqual([row['uv'] for row in package['faceTextures']], [row['uv'] for row in source['design']['faceTextures']])
        self.assertEqual(len(package['faceMaterials']), 5212)
        # Renderer corner fixture uses the original, pre-seam mesh and material ordering.
        self.assertEqual((ASSETS / 'visual.bin').read_bytes(), b'SCOUTVZ1' + encode_visual(source['design'])[8:])

    def test_open_and_solid_witnesses_are_bound_to_source(self):
        result = clearance_fixtures(definition())
        self.assertEqual(result, json.loads(FIXTURES.read_bytes()))
        self.assertEqual(len(result['openRoutes']), 4)
        self.assertEqual(len(result['solidRoutes']), 4)
        self.assertGreater(min(row['provedLowerGapMetres'] for row in result['openRoutes']), .57)
        self.assertTrue(all(row['expectedPassed'] for row in result['openRoutes']))
        self.assertTrue(all(not row['expectedPassed'] for row in result['solidRoutes']))
        for row in result['solidRoutes']:
            for a, b, witness in zip(row['start'], row['end'], row['supportInteriorWitness'], strict=True):
                self.assertAlmostEqual((a+b)/2, witness)
        self.assertGreater(min(result['stationAperture']['alignedProjectionMarginMetres']), 43)
        self.assertGreater(result['stationAperture']['offsetProjectionExcessMetres'], 7)

    def test_original_mutation_is_refused_before_geometry(self):
        with tempfile.TemporaryDirectory() as tmp:
            copied = Path(tmp)/'sh033'
            shutil.copytree(ASSETS, copied)
            path = copied/'native-export.json'
            original = path.read_bytes()
            path.write_bytes(original.replace(b'SH033', b'SH032', 1))
            with self.assertRaisesRegex(ValueError, 'Changed Scout source native-export.json'):
                definition(copied)

    def test_studio_cli_writes_and_checks_both_outputs(self):
        with patch.object(sys, 'argv', ['prepare', '--check']):
            runpy.run_path(studio.__file__, run_name='__main__')
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            output, fixtures = folder / 'definition.json', folder / 'fixtures.json'
            flags = ['--output', str(output), '--fixtures', str(fixtures)]
            studio.main(flags)
            self.assertEqual(output.read_bytes(), OUTPUT.read_bytes())
            self.assertEqual(fixtures.read_bytes(), FIXTURES.read_bytes())
            studio.main([*flags, '--check'])
            studio.main(['--output', str(output), '--check'])
            studio.main(['--fixtures', str(fixtures), '--check'])
            for path, message in ((output, 'definition'), (fixtures, 'clearance evidence')):
                with self.subTest(path=path):
                    prior = path.read_bytes()
                    path.write_bytes(b'stale')
                    with self.assertRaisesRegex(ValueError, message):
                        studio.main([*flags, '--check'])
                    self.assertEqual(path.read_bytes(), b'stale')
                    path.write_bytes(prior)

    def test_check_rejects_either_missing_file_before_generation_or_content_reads(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            missing = folder / 'missing.json'
            stale = folder / 'stale.json'
            stale.write_bytes(b'stale')
            for output, fixtures in ((missing, stale), (stale, missing)):
                with self.subTest(output=output, fixtures=fixtures):
                    with patch.object(studio, 'definition') as build, patch.object(Path, 'read_bytes') as read:
                        with self.assertRaisesRegex(ValueError, 'both generated files'):
                            studio.main(['--check', '--output', str(output), '--fixtures', str(fixtures)])
                        build.assert_not_called()
                        read.assert_not_called()
                    self.assertEqual(stale.read_bytes(), b'stale')
                    self.assertFalse(missing.exists())

    def test_invalid_destination_preserves_both_files_in_each_mode(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            first = folder / 'first.json'
            first.write_bytes(b'first')
            second = folder / 'second.json'
            second.write_bytes(b'second')
            invalid_pairs = [(FIXTURES, second), (first, OUTPUT), (first, first),
                             (first, folder / 'FIRST.json'), (first, folder / 'notes.txt'),
                             (first, folder / 'missing' / second.name), (folder / '..' / first.name, second)]
            for output, fixtures in invalid_pairs:
                for mode in ([], ['--check']):
                    with self.subTest(output=output, fixtures=fixtures, mode=mode):
                        with patch.object(studio, 'definition') as build, self.assertRaises(ValueError):
                            studio.main(['--output', str(output), '--fixtures', str(fixtures), *mode])
                        build.assert_not_called()
                        self.assertEqual(first.read_bytes(), b'first')
                        self.assertEqual(second.read_bytes(), b'second')

    def test_redirected_scratch_destinations_are_refused(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            source = folder / 'original.json'
            source.write_bytes(b'original')
            linked = folder / 'linked.json'
            parent = folder / 'linked-parent'
            try:
                linked.symlink_to(source)
                parent.symlink_to(folder, target_is_directory=True)
            except OSError as error:
                self.skipTest(f'Symbolic links unavailable: {error}')
            for path in (linked, parent / 'new.json'):
                with self.subTest(path=path), self.assertRaises(ValueError):
                    studio.main(['--output', str(folder / 'new.json'), '--fixtures', str(path)])
            self.assertEqual(source.read_bytes(), b'original')
            self.assertFalse((folder / 'new.json').exists())

    def test_replacing_shared_scratch_entries_preserves_other_links(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            original = folder / 'original.json'
            original.write_bytes(b'original')
            output, fixtures = folder / 'definition.json', folder / 'fixtures.json'
            output.hardlink_to(original)
            fixtures.hardlink_to(original)
            studio.main(['--output', str(output), '--fixtures', str(fixtures)])
            self.assertEqual(output.read_bytes(), OUTPUT.read_bytes())
            self.assertEqual(fixtures.read_bytes(), FIXTURES.read_bytes())
            self.assertEqual(original.read_bytes(), b'original')

    def test_validator_cli_binds_inputs_routes_and_process_results(self):
        receipt = json.loads(OUTPUT.with_name('VALIDATOR-RECEIPT.json').read_bytes())
        cases = iter([receipt['positive'], *receipt['negative']])
        package = json.loads(OUTPUT.read_bytes())
        solids = {r['name']: r for r in json.loads(FIXTURES.read_bytes())['solidRoutes']}

        def replay_validator(command, **_options):
            binary, action, source, flag, target = command
            self.assertEqual((binary, action, flag), (str(validator), 'validate', '--report'))
            self.assertFalse(Path(target).exists())
            case = next(cases)
            routes = package['clearances']
            if case['exitCode']:
                route = solids[case['label']]
                routes = [{k: route[k] for k in ('name', 'start', 'end', 'radiusMetres')}]
            self.assertEqual(json.loads(Path(source).read_bytes()), {**package, 'clearances': routes})
            reply = {'valid': case['exitCode'] == 0, 'clearances': case['clearances'],
                     'diagnostics': case['diagnostics'], 'supportGroups': package['provenance']['groupNames']}
            Path(target).write_text(json.dumps(reply), encoding='utf-8')
            return subprocess.CompletedProcess(command, case['exitCode'], stderr=b'')

        with tempfile.TemporaryDirectory() as temp:
            validator = Path(temp).resolve() / 'validator'
            validator.write_bytes(b'validator protocol fixture')
            with patch.object(studio.subprocess, 'run', side_effect=replay_validator) as process:
                with redirect_stdout(StringIO()) as stdout:
                    studio.main(['--check', '--validator', str(validator)])
            self.assertEqual(process.call_count, 5)
            self.assertEqual(json.loads(stdout.getvalue()),
                             {**receipt, 'validatorSHA256': hashlib.sha256(validator.read_bytes()).hexdigest()})

    def test_replay_pins_match_committed_inputs_and_tools(self):
        pins = json.loads(OUTPUT.with_name('CRITERIA.json').read_bytes())['replayPins']
        for name, digest in pins.items():
            with self.subTest(name=name):
                self.assertEqual(hashlib.sha256((studio.ROOT / name).read_bytes()).hexdigest(), digest)

    def test_actual_station_triangles_and_native_lip_crossing(self):
        with BytesIO() as raw, TextIOWrapper(raw, encoding='utf-8') as stream, redirect_stdout(stream):
            runpy.run_path(str(Path(__file__).with_name('verify_panther_scout_station.py')), run_name='__main__')
            self.assertEqual(raw.getvalue(), OUTPUT_REPORT.read_bytes())
            report = json.loads(raw.getvalue())
        self.assertEqual(report['aligned']['minimumSeparationMillimetres'], 43218)
        self.assertEqual(report['offsetOpening']['minimumSeparationMillimetres'], 979)
        crossing = report['offsetLipContact']
        self.assertEqual(crossing['stationFace'], 482)
        self.assertEqual(crossing['nativePointMetres'], [0.0,-.524,17.0])
        self.assertEqual(crossing['crossingFraction'], .5)
        self.assertGreater(min(crossing['barycentrics']), 0)
        self.assertFalse(crossing['expectedClear'])

    def test_fit_cli_identifies_the_support_that_failed_certification(self):
        first_group = json.loads(OUTPUT.read_bytes())['provenance']['groupNames'][0]
        with patch.object(fit, 'audit_fan', side_effect=ValueError('invalid support')):
            with self.assertRaisesRegex(ValueError, 'Unable to certify Scout source support ' + first_group):
                runpy.run_path(str(Path(__file__).with_name('measure_panther_scout_fit.py')), run_name='__main__')

    def test_retained_fit_bounds_and_independent_mesh_witnesses(self):
        with redirect_stdout(StringIO()) as stdout:
            runpy.run_path(str(Path(__file__).with_name('measure_panther_scout_fit.py')), run_name='__main__')
        report = json.loads(stdout.getvalue())
        archived = json.loads(OUTPUT.with_name('SURFACE-FIT.json').read_bytes())
        self.assertEqual([r['group'] for r in report['perGroup']], [r['group'] for r in archived['perGroup']])
        self.assertEqual(report['packageSHA256'], hashlib.sha256(OUTPUT.read_bytes()).hexdigest())
        self.assertEqual(report['groups'], 35)
        self.assertEqual(len(report['perGroup']), 35)
        for domain, minimum, maximum in [('detailed',437,1001), ('native',2164,2292)]:
            summary = report['summary'][domain]
            self.assertEqual(summary['largestSample']['certifiedLowerMillimetres'], minimum)
            self.assertEqual(summary['fullUpperMillimetres'], maximum)
            self.assertEqual(max(row['comparisons'][domain]['fullRoundedPieceUpperMillimetres']
                                 for row in report['perGroup']), maximum)
            self.assertLess(minimum, maximum)
        self.assertEqual(report['originalCrossSourceDiscrepancy']['detailed']['strictLowerMillimetres'], 88)
        self.assertEqual(report['originalCrossSourceDiscrepancy']['native']['strictLowerMillimetres'], 1848)


if __name__ == '__main__':
    unittest.main()
