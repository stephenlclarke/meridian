"""Run both original Buffalo surface certifications through their commands."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import runpy
import unittest

import measure_buffalo_air
import measure_buffalo_mk2_air


class BuffaloSurfaceReplay(unittest.TestCase):
    def test_corrected_meshes_retain_both_certified_surfaces(self):
        root = Path(__file__).resolve().parents[1]
        for driver, folder in ((measure_buffalo_air, 'sh013-buffalo'),
                               (measure_buffalo_mk2_air, 'sh014-buffalo-mk2')):
            with self.subTest(hull=folder):
                reference = json.loads((root / 'integration' / folder / 'SURFACE-FIT.json').read_bytes())
                output = StringIO()
                with redirect_stdout(output):
                    runpy.run_path(driver.__file__, run_name='__main__')
                replay = json.loads(output.getvalue())
                self.assertEqual(replay['hull'], reference['hull'])
                self.assertEqual([row['piece'] for row in replay['pieces']],
                                 [row['piece'] for row in reference['pieces']])
                self.assertEqual(replay['summary'].keys(), reference['summary'].keys())
                for source, record in replay['summary'].items():
                    expected = reference['summary'][source]
                    self.assertGreaterEqual(record['largestSample']['certifiedLowerMillimetres'],
                                            expected['largestSample']['certifiedLowerMillimetres'])
                    self.assertLessEqual(record['fullUpperMillimetres'], expected['fullUpperMillimetres'])
                    self.assertEqual(record['fullUpperMillimetres'], max(
                        row['sourceComparisons'][source]['fullPieceSurfaceUpperMillimetres']
                        for row in replay['pieces']
                    ))
