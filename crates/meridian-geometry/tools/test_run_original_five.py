"""Host binding regressions. These never start a Rust process or construct a hull."""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location('whole_five_host', Path(__file__).with_name('run_original_five.py'))
HOST = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(HOST)


class SourceBindingTests(unittest.TestCase):
    def fixture(self, root):
        names = ['Cargo.toml', 'Cargo.lock', 'crates/meridian-geometry/Cargo.toml',
                 'crates/meridian-geometry/src/bin/original_five.rs',
                 'crates/meridian-geometry/tools/run_original_five.py',
                 'crates/meridian-geometry/fixtures/ORIGINAL-BINDINGS.json',
                 'crates/meridian-geometry/integration/WHOLE-FIVE-CRITERIA.json']
        names += ['crates/meridian-geometry/src/' + name + '.rs' for name in
                  ('lib', 'adapter', 'arrangement', 'budget', 'certificate', 'exact',
                   'source', 'sections', 'section_arrangement')]
        names += ['crates/meridian-geometry/fixtures/' + ident + '.facets' for ident in
                  ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')]
        for name in names:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
        fixtures = root / 'crates/meridian-geometry/fixtures'
        bindings = [
            {'id': ident, 'exportSHA256': HOST.digest(fixtures / f'{ident}.facets')}
            for ident in ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')
        ]
        (fixtures / 'ORIGINAL-BINDINGS.json').write_text(json.dumps(bindings))
        return {'commit': '1' * 40, 'tree': '2' * 40,
                'files': {name: {'sha256': HOST.digest(root / name)} for name in names}}

    def test_exact_commit_tree_files_and_helper_binding(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            manifest = self.fixture(root)
            with patch.object(HOST, '__file__', str(root / 'crates/meridian-geometry/tools/run_original_five.py')):
                self.assertEqual(HOST.verify_source(root, manifest), ('1' * 40, '2' * 40))

    def test_missing_library_or_input_binding_refuses(self):
        for name in ('crates/meridian-geometry/src/certificate.rs',
                     'crates/meridian-geometry/src/section_arrangement.rs',
                     'crates/meridian-geometry/fixtures/SH016.facets'):
            with self.subTest(name=name), tempfile.TemporaryDirectory() as folder:
                root = Path(folder).resolve()
                manifest = self.fixture(root)
                del manifest['files'][name]
                with self.assertRaisesRegex(ValueError, 'binding misses'):
                    HOST.verify_source(root, manifest)

    def test_changed_source_bytes_refuse(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            manifest = self.fixture(root)
            (root / 'crates/meridian-geometry/fixtures/SH011.facets').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'binding mismatch'):
                HOST.verify_source(root, manifest)

    def test_changed_original_bytes_refuse_even_with_updated_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            manifest = self.fixture(root)
            name = 'crates/meridian-geometry/fixtures/SH011.facets'
            (root / name).write_bytes(b'changed')
            manifest['files'][name]['sha256'] = HOST.digest(root / name)
            with patch.object(HOST, '__file__', str(root / 'crates/meridian-geometry/tools/run_original_five.py')):
                self.assertEqual(HOST.verify_source(root, manifest), ('1' * 40, '2' * 40))
                with self.assertRaisesRegex(ValueError, 'pinned SHA-256: SH011'):
                    HOST.verify_original_exports(root)

    def test_escaped_or_symlink_source_refuses(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder).resolve()
            manifest = self.fixture(root)
            manifest['files']['../outside'] = {'sha256': hashlib.sha256(b'').hexdigest()}
            with self.assertRaisesRegex(ValueError, 'Unsafe source'):
                HOST.verify_source(root, manifest)
            del manifest['files']['../outside']
            name = 'crates/meridian-geometry/fixtures/SH010.facets'
            path = root / name
            path.unlink()
            path.symlink_to(root / 'Cargo.toml')
            with self.assertRaisesRegex(ValueError, 'escapes frozen'):
                HOST.verify_source(root, manifest)

class TerminalBindingTests(unittest.TestCase):
    def refusal(self, row, kind):
        after = 2000001 if kind == 'Operations' else 20
        row['operations'] = after
        row['failure'].update(kind=kind, operationsAtRefusal=after)
        row['bodies'][1]['chargedOperationDelta'] = after - 10
        if kind in ('Operations', 'Storage'):
            storage = kind == 'Storage'
            row['budgetRejection'] = dict(
                kind=kind, source=None, operationBase=0, storageBase=0,
                operationsBefore=after if storage else after - 1, operationsAfter=after,
                attemptedOperations=0 if storage else 1, retainedBeforeCleanup=79000 if storage else 0,
                attemptedScratch=97216 if storage else 0, requiredMemberships=176216 if storage else None,
                activeLimits=dict(operations=2000000, storageMemberships=100000))
        else:
            row['budgetRejection'] = None
        row['peakStorageMemberships'] = 176216 if kind == 'Storage' else 20
        row['peakAdmittedReservationMemberships'] = 79000 if kind == 'Storage' else 20
        row['bodies'][1]['peakStorageAtBodyTerminal'] = row['peakStorageMemberships']

    def terminal(self):
        ids = ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')
        names = ('bound_original_decode', 'original_construction', 'source_and_affine_fields',
                 'complete_facet_certificates', 'closed_topology_and_limits')
        exports = {ident: str(index) * 64 for index, ident in enumerate(ids)}
        cases = []
        for ident in ids:
            bodies = [{'name': name, 'sourceAsset': ident, 'sourceInputSHA256': exports[ident],
                       'status': status, 'chargedOperationDelta': None if status == 'UNRUN' else 10,
                       'peakStorageAtBodyTerminal': None if status == 'UNRUN' else 20}
                      for name, status in zip(names, ('PASS', 'REFUSED', 'UNRUN', 'UNRUN', 'UNRUN'), strict=True)]
            cases.append({'id': ident, 'bodies': bodies, 'completeCandidateReturned': False,
                          'allCandidateChecksPassed': False, 'fleetAdmission': False,
                          'operations': 20, 'peakStorageMemberships': 20, 'peakAdmittedReservationMemberships': 20,
                          'retainedBudgetMembershipsAtTerminal': 0,
                          'limits': dict(operations=2000000, storageMemberships=100000, rationalBits=4096, triangles=512),
                          'failure': {'kind': 'Operations', 'source': None, 'operationsAtRefusal': 20, 'detail': 'bounded fixture'}})
        for row in cases:
            self.refusal(row, 'Operations')
        return {'status': 'ORIGINAL_GEOMETRY_BLOCKERS_RETAINED', 'declaredBodies': 25,
                'cases': cases, 'bodiesPass': 5, 'bodiesRefused': 5,
                'bodiesFail': 0, 'bodiesUnrun': 15, 'all171Accepted': False,
                'nativeAcceptance': False}, exports

    def test_typed_refusal_and_unrun_terminal_binds_every_body(self):
        terminal, exports = self.terminal()
        HOST.validate_terminal(terminal, 1, exports)

    def test_candidate_or_dependent_pass_after_refusal_is_rejected(self):
        terminal, exports = self.terminal()
        terminal['cases'][0]['completeCandidateReturned'] = True
        with self.assertRaisesRegex(ValueError, 'candidate disagrees'):
            HOST.validate_terminal(terminal, 1, exports)
        terminal, exports = self.terminal()
        self.refusal(terminal['cases'][0], 'Storage')
        body = terminal['cases'][0]['bodies'][2]
        body.update(status='PASS', chargedOperationDelta=0, peakStorageAtBodyTerminal=20)
        with self.assertRaisesRegex(ValueError, 'failed dependency'):
            HOST.validate_terminal(terminal, 1, exports)

    def test_semantic_failure_is_fail_and_cannot_be_guard_refusal(self):
        for kind in ('InvalidInput', 'Degenerate', 'ConflictingFields', 'NonManifold',
                     'UncertifiedContact', 'InvalidWitness'):
            with self.subTest(kind=kind):
                terminal, exports = self.terminal()
                self.refusal(terminal['cases'][0], kind)
                with self.assertRaisesRegex(ValueError, 'typed failure disagrees'):
                    HOST.validate_terminal(terminal, 1, exports)
                terminal['cases'][0]['bodies'][1]['status'] = 'FAIL'
                terminal.update(bodiesRefused=4, bodiesFail=1)
                HOST.validate_terminal(terminal, 1, exports)

    def test_guard_failure_kind_and_missing_failure_are_checked(self):
        for kind in ('Operations', 'Storage', 'Rational', 'TriangleLimit'):
            terminal, exports = self.terminal()
            self.refusal(terminal['cases'][0], kind)
            HOST.validate_terminal(terminal, 1, exports)
        for failure in (None, {}, {'kind': 'Unknown'}):
            with self.subTest(failure=failure):
                terminal, exports = self.terminal()
                terminal['cases'][0]['failure'] = failure
                with self.assertRaisesRegex(ValueError, 'typed failure|failure kind'):
                    HOST.validate_terminal(terminal, 1, exports)

    def test_measurements_cannot_hide_success_past_operations_or_storage_limits(self):
        terminal, exports = self.terminal()
        for row in terminal['cases']:
            row.update(completeCandidateReturned=True, allCandidateChecksPassed=True,
                       operations=2000005, failure=None)
            for body in row['bodies']:
                body.update(status='PASS', chargedOperationDelta=400001, peakStorageAtBodyTerminal=20)
        terminal.update(bodiesPass=25, bodiesRefused=0, bodiesUnrun=0)
        with self.assertRaisesRegex(ValueError, 'passed beyond'):
            HOST.validate_terminal(terminal, 0, exports)

        terminal, exports = self.terminal()
        terminal['cases'][0]['bodies'][0]['peakStorageAtBodyTerminal'] = 100001
        with self.assertRaisesRegex(ValueError, 'passed beyond'):
            HOST.validate_terminal(terminal, 1, exports)

    def test_operation_total_and_measurement_types_match_each_body(self):
        for value in (-1, True, 10.5):
            terminal, exports = self.terminal()
            terminal['cases'][0]['bodies'][0]['chargedOperationDelta'] = value
            with self.subTest(value=value), self.assertRaisesRegex(ValueError, 'non-negative integers'):
                HOST.validate_terminal(terminal, 1, exports)
        terminal, exports = self.terminal()
        terminal['cases'][0]['operations'] += 1
        with self.assertRaisesRegex(ValueError, 'operations differ'):
            HOST.validate_terminal(terminal, 1, exports)

    def test_results_reject_stale_compiled_binding_and_missing_case(self):
        terminal, _ = self.terminal()
        with tempfile.TemporaryDirectory() as folder:
            project = Path(folder)
            results = project / 'results'
            results.mkdir()
            binding = project / 'binding.json'
            binding.write_bytes(b'binding')
            (results / 'EXECUTION-BINDING.json').write_bytes(binding.read_bytes())
            for subdir, name in [('fixtures', 'ORIGINAL-BINDINGS.json'),
                                 ('integration', 'WHOLE-FIVE-CRITERIA.json')]:
                source = project / 'crates/meridian-geometry' / subdir / name
                source.parent.mkdir(parents=True, exist_ok=True)
                source.write_text(name)
                (results / name).write_text(name)
            (results / 'TERMINAL.json').write_text(json.dumps(terminal))
            for row in terminal['cases']:
                (results / (row['id'] + '-CASE.json')).write_text(json.dumps(row))
            HOST.verify_result_files(project, results, terminal, binding)
            (results / 'ORIGINAL-BINDINGS.json').write_bytes(b'stale')
            with self.assertRaisesRegex(ValueError, 'differs from verified binding'):
                HOST.verify_result_files(project, results, terminal, binding)
            (results / 'ORIGINAL-BINDINGS.json').write_text('ORIGINAL-BINDINGS.json')
            (results / 'SH010-CASE.json').unlink()
            with self.assertRaises(FileNotFoundError):
                HOST.verify_result_files(project, results, terminal, binding)

    def test_candidate_binds_style_plane_uv_and_projected_triangle(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            original, mesh, witness = (root / name for name in ('source', 'candidate', 'witness'))
            good = ('meridian-exact-facets-v1 1\n'
                    '0 0 61 0/1 0/1 1/1 0/1 0/1 1/1 0/1 1/1 1/1 0/1 0/1 1/1 1/1 0/1 1/1\n')
            original.write_text(good)
            mesh.write_text(good)
            a, b, c = ['0', '0'], ['1', '0'], ['0', '1']
            rows = dict(source=[0, 0], twiceArea='1', classifiedCells=[[a, b, c]],
                        physicalSegments=[[a, b], [b, c], [c, a]], protectedPoints=[a, b, c],
                        outputTriangles=[[a, b, c]],
                        contactStars=[dict(point=point, boundaryPath=True, sectors=[edge])
                                      for point, edge in [(a, [c, b]), (b, [a, c]), (c, [b, a])]])
            witness.write_text(json.dumps(dict(exactVolume='1/6', witnesses=[rows])))
            with self.assertRaisesRegex(ValueError, 'closed oriented surface'):
                HOST.verify_candidate(original, mesh, witness)
            p0, px, py, pz = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)]
            with self.assertRaisesRegex(ValueError, 'rational bit limit'):
                HOST.evidence_points([['1/' + str(1 << 4096), '0']], size=1)
            HOST.verify_closed_surface([[p0, py, px], [p0, px, pz],
                                        [p0, pz, py], [px, py, pz]])
            for changed, error in [
                ('meridian-exact-facets-v1 1\n0 0\n', 'incomplete facet'),
                (good.replace(' 61 ', ' 62 '), 'source style'),
                (good[:-4] + '1/2\n', 'source plane or UV'),
                (good[:-4] + '1/0\n', 'invalid rational denominator'),
                (good.replace(' 1/1 0/1 1/1 1/1 0/1 ', ' 2/1 0/1 1/1 2/1 0/1 '),
                 'outside its original facet'),
            ]:
                mesh.write_text(changed)
                with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                    HOST.verify_candidate(original, mesh, witness)
            mesh.write_text(good)
            with self.assertRaisesRegex(ValueError, 'disconnected contact link'):
                HOST.verify_link([(1, 2), (2, 3), (3, 1), (4, 5), (5, 6), (6, 4)], False)
            witness.write_text(json.dumps(dict(exactVolume='99', witnesses=[rows])))
            with self.assertRaisesRegex(ValueError, 'exact volume disagrees'):
                HOST.verify_candidate(original, mesh, witness)
            witness.write_text(json.dumps(dict(exactVolume='1/6', witnesses=[dict(rows, contactStars=[])])))
            with self.assertRaisesRegex(ValueError, 'contact stars disagree'):
                HOST.verify_candidate(original, mesh, witness)
            translated = [['1', '1'], ['2', '1'], ['1', '2']]
            for invalid, error in [
                (dict(rows, classifiedCells=[translated]), 'outside its original facet'),
                (dict(rows, protectedPoints=[['2', '2']]), 'outside its original facet'),
                (dict(rows, physicalSegments=[]), 'omitted a physical source edge'),
                (dict(rows, protectedPoints=[a, b]), 'omitted a protected physical endpoint'),
                (dict(rows, physicalSegments=[[['2', '2'], ['3', '2']]]), 'outside its original facet'),
                (dict(rows, physicalSegments=[[a, ['1/2', '1/2']]]), 'physical segment coverage'),
                (dict(rows, protectedPoints=[['1/4', '1/4']]), 'protected point'),
                (dict(rows, contactStars=[dict(star, boundaryPath=False)
                                         for star in rows['contactStars']]), 'contact stars disagree'),
            ]:
                witness.write_text(json.dumps(dict(exactVolume='1/6', witnesses=[invalid])))
                with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                    HOST.verify_candidate(original, mesh, witness)

    def test_source_sections_require_interior_segments_and_protected_crossings(self):
        source = (0, 0)
        fixture = [
            [(0, 0, 0), (4, 0, 0), (0, 4, 0)],
            [(1, -1, -1), (1, 5, -1), (1, -1, 1)],
            [(-1, 1, -1), (5, 1, -1), (-1, 1, 1)],
            [('1/2', '1/2', 0), (0, 0, 1), (1, 0, 1)],
        ]
        originals = {
            (0, i): (b'a', [tuple(map(HOST.Fraction, (*point, 0, 0))) for point in face])
            for i, face in enumerate(fixture)
        }
        bounds = {identity: HOST.bounds_xyz(face) for identity, (_, face) in originals.items()}
        a, b, c = ['0', '0'], ['4', '0'], ['0', '4']
        vertical = [['1', '0'], ['1', '2']]
        horizontal = [['0', '1'], ['2', '1']]
        isolated = ['1/2', '1/2']
        crossing = ['1', '1']
        physical = [[a, b], [b, c], [c, a], vertical, horizontal, [isolated, isolated]]
        protected = [a, b, c, *vertical, *horizontal, isolated, crossing]
        p, q, r = ['2', '1'], ['3', '0'], ['3', '1']
        witness = dict(source=[0, 0], twiceArea='1', classifiedCells=[[p, q, r]],
                       physicalSegments=physical, protectedPoints=protected,
                       outputTriangles=[[p, q, r]],
                       contactStars=[dict(point=point, boundaryPath=True, sectors=[edge])
                                     for point, edge in [(p, [r, q]), (q, [p, r]), (r, [q, p])]])

        self.assertEqual(sum(HOST.certified_triangles(witness, source, originals, bounds).values()), 1)
        for invalid, error in [
            (dict(witness, physicalSegments=[edge for edge in physical if edge != vertical]),
             'segments disagree with original facet sections'),
            (dict(witness, protectedPoints=[point for point in protected if point != crossing]),
             'points disagree with original physical contacts'),
        ]:
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                HOST.certified_triangles(invalid, source, originals, bounds)

    def test_closed_shell_winding_matches_nesting_even_with_positive_total_volume(self):
        def tetrahedron(offset, size):
            p, x, y, z = [
                tuple(HOST.Fraction(offset + size * value) for value in point)
                for point in ((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1))
            ]
            return [[p, y, x], [p, x, z], [p, z, y], [x, y, z]]

        large = tetrahedron(0, 12)
        small = tetrahedron(2, 2)
        cavity = [face[::-1] for face in small]
        separate = tetrahedron(20, 5)
        HOST.verify_closed_surface(large + cavity + separate)
        with self.assertRaisesRegex(ValueError, 'winding disagrees'):
            HOST.verify_closed_surface(large + small + separate)
        self.assertGreater(sum(map(HOST.signed_volume_term, cavity + separate)), 0)
        with self.assertRaisesRegex(ValueError, 'winding disagrees'):
            HOST.verify_closed_surface(cavity + separate)

    def test_terminal_status_and_case_limits_must_match_the_frozen_criteria(self):
        terminal, exports = self.terminal()
        terminal['status'] = 'COMPLETE_RUST_CANDIDATES_CHECKED'
        with self.assertRaisesRegex(ValueError, 'status disagrees'):
            HOST.validate_terminal(terminal, 1, exports)
        terminal, exports = self.terminal()
        terminal['cases'][0]['limits']['triangles'] += 1
        with self.assertRaisesRegex(ValueError, 'changed a frozen case limit'):
            HOST.validate_terminal(terminal, 1, exports)

    def test_guard_snapshot_refuses_an_early_or_disconnected_charge(self):
        terminal, exports = self.terminal()
        row = terminal['cases'][0]
        row['operations'] = 20
        row['bodies'][1]['chargedOperationDelta'] = 10
        row['failure']['operationsAtRefusal'] = 20
        row['budgetRejection'].update(operationsBefore=19, operationsAfter=20)
        with self.assertRaisesRegex(ValueError, 'did not cross its work limit'):
            HOST.validate_terminal(terminal, 1, exports)

        self.refusal(row, 'Storage')
        row['peakStorageMemberships'] = row['bodies'][1]['peakStorageAtBodyTerminal'] = 80000
        row['budgetRejection'].update(attemptedScratch=1000, requiredMemberships=80000)
        with self.assertRaisesRegex(ValueError, 'did not cross its storage limit'):
            HOST.validate_terminal(terminal, 1, exports)

    def test_refused_attempt_is_distinct_from_admitted_reservation(self):
        terminal, exports = self.terminal()
        row = terminal['cases'][0]
        self.refusal(row, 'Storage')
        row['peakAdmittedReservationMemberships'] = 79000
        row['retainedBudgetMembershipsAtTerminal'] = 79000
        HOST.validate_terminal(terminal, 1, exports)
        row['peakAdmittedReservationMemberships'] = 176216
        with self.assertRaisesRegex(ValueError, 'confuses admitted storage'):
            HOST.validate_terminal(terminal, 1, exports)


if __name__ == '__main__':
    unittest.main()
