from pathlib import Path
import tempfile
import unittest

import verify_styled_material_faces as verifier


class StyledMaterialEvidence(unittest.TestCase):
    def test_independent_expected_styled_values_bind_all_source_faces(self):
        for hull, glass_count in [("SH012", 984), ("SH019", 960)]:
            faces, _, _ = verifier.source_faces(hull)
            self.assertEqual(sum(verifier.STYLED[raw] == (100, 175, 188) for _, raw in faces), glass_count)
            self.assertEqual(sum(verifier.STYLED[raw] == (100, 150, 132) for _, raw in faces), 256)

    def test_styled_receipt_rejects_raw_wrong_and_missing_pixels(self):
        faces = [(2156, (116, 191, 204)), (2436, (185, 235, 217))]
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder)
            pixels = bytearray(320 * 256 * 3)
            start_a, start_b = (4 * 320 + 4) * 3, (4 * 320 + 12) * 3
            pixels[start_a:start_a + 3] = bytes((100, 175, 188))
            pixels[start_b:start_b + 3] = bytes((100, 150, 132))
            ppm = directory / "SH012-styled-material-faces.ppm"
            tsv = directory / "SH012-styled-material-faces.tsv"
            header = "source_face\tx\ty\tsource_raw_rgb\tstyled_expected_rgb\tactual_rgb\n"
            rows = "2156\t4\t4\t116,191,204\t100,175,188\t100,175,188\n2436\t12\t4\t185,235,217\t100,150,132\t100,150,132\n"
            ppm.write_bytes(b"P6\n320 256\n255\n" + pixels)
            tsv.write_text(header + rows)
            self.assertEqual(verifier.verify_styled_grid(directory, "SH012", faces), 2)
            tsv.write_text(header + rows.splitlines(keepends=True)[0])
            with self.assertRaisesRegex(ValueError, "incomplete"):
                verifier.verify_styled_grid(directory, "SH012", faces)
            tsv.write_text(header + rows.replace("116,191,204", "100,175,188"))
            with self.assertRaisesRegex(ValueError, "styled receipt mismatch"):
                verifier.verify_styled_grid(directory, "SH012", faces)
            tsv.write_text(header + rows)
            for wrong in [(116, 191, 204), (100, 150, 132), (0, 0, 0)]:
                pixels[start_a:start_a + 3] = bytes(wrong)
                ppm.write_bytes(b"P6\n320 256\n255\n" + pixels)
                with self.assertRaisesRegex(ValueError, "styled GPU colour mismatch"):
                    verifier.verify_styled_grid(directory, "SH012", faces)

    def test_visible_whole_hull_receipts_match_actual_ppms(self):
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder)
            poses = ["front", "oblique", "upper", "aft"]
            width, height = verifier.WHOLE_HULL_SIZE
            prefix = f"P6\n{width} {height}\n255\n".encode()
            blank = bytearray(width * height * 3)

            def write_views(hull, donor, impostor=False):
                rows = ["pose\tstyled_glazing_pixels\tstyled_emitter_pixels\n"]
                for pose, counts, centres, silhouette in zip(
                    poses, verifier.POSE_MATERIAL_PIXELS[donor],
                    verifier.POSE_MATERIAL_CENTRES[donor], verifier.POSE_SILHOUETTES[donor], strict=True
                ):
                    pixels = blank[:]
                    coverage, (left, top, right, bottom) = silhouette
                    if not impostor:
                        for plane, rgb in [
                            ("silhouette", b"@@@"),
                            ("glazing", bytes((100, 175, 188))),
                            ("emitter", bytes((100, 150, 132))),
                        ]:
                            for index, value in enumerate(verifier.archived_mask(donor, pose, plane)):
                                for bit in range(value.bit_length()):
                                    if value & (1 << bit):
                                        offset = (index * 8 + bit) * 3
                                        pixels[offset:offset + 3] = rgb
                    else:
                        for index, (colour, count, centre) in enumerate(
                            zip(verifier.STYLED.values(), counts, centres, strict=True)
                        ):
                            cx, cy = centre or (left + 1 + 3 * index, top + 1)
                            side = int(count ** 0.5) + 1
                            for point in range(count):
                                x = cx - side // 2 + point % side
                                y = cy - side // 2 + point // side
                                offset = (y * width + x) * 3
                                pixels[offset:offset + 3] = bytes(colour)
                        needed = coverage - sum(counts)
                        candidates = [bottom * width + right, top * width + left]
                        candidates.extend(
                            y * width + x for y in range(top, bottom + 1) for x in range(left, right + 1)
                        )
                        for point in candidates:
                            offset = point * 3
                            if pixels[offset:offset + 3] == b"\0\0\0":
                                pixels[offset:offset + 3] = b"@@@"
                                needed -= 1
                                if not needed:
                                    break
                    (directory / f"{hull}-{pose}-styled-solid.ppm").write_bytes(prefix + pixels)
                    rows.append(f"{pose}\t{counts[0]}\t{counts[1]}\n")
                (directory / f"{hull}-styled-visible.tsv").write_text("".join(rows))

            front = directory / "SH019-front-styled-solid.ppm"
            oblique = directory / "SH019-oblique-styled-solid.ppm"
            receipt = directory / "SH019-styled-visible.tsv"
            write_views("SH019", "SH019")
            write_views("SH012", "SH012")
            seen = set()
            self.assertEqual(verifier.verify_visible_hull(directory, "SH019", seen), [1738, 510])
            self.assertEqual(verifier.verify_visible_hull(directory, "SH012", seen), [2485, 675])
            write_views("SH012", "SH019")
            with self.assertRaisesRegex(ValueError, "duplicated whole-hull pose"):
                verifier.verify_visible_hull(directory, "SH012", seen)
            write_views("SH019", "SH012")
            with self.assertRaisesRegex(ValueError, "archived hull profile"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019", impostor=True)
            with self.assertRaisesRegex(ValueError, "archived silhouette"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            front_pixels, oblique_pixels = front.read_bytes(), oblique.read_bytes()
            front.write_bytes(oblique_pixels)
            oblique.write_bytes(front_pixels)
            receipt.write_text(receipt.read_text().replace("front\t316\t0", "front\t320\t0")
                               .replace("oblique\t320\t0", "oblique\t316\t0"))
            with self.assertRaisesRegex(ValueError, "archived pose"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            oblique.write_bytes(front.read_bytes())
            with self.assertRaisesRegex(ValueError, "duplicated whole-hull pose"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            front.write_bytes(b"P6\n2 1\n255\n" + bytes((100, 175, 188, 100, 150, 132)))
            with self.assertRaisesRegex(ValueError, "invalid whole-hull PPM"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            _, _, _, body = front.read_bytes().split(b"\n", 3)
            without_hull = body.replace(b"@@@", b"\0\0\0")
            front.write_bytes(prefix + without_hull)
            with self.assertRaisesRegex(ValueError, "silhouette coverage"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            aft = directory / "SH019-aft-styled-solid.ppm"
            source = aft.read_bytes()[len(prefix):]
            emitter = bytes(verifier.STYLED[(185, 235, 217)])
            old_pixels = verifier.pixel_positions(source, emitter)
            altered = bytearray(source.replace(emitter, b"@@@"))
            cx, cy = verifier.POSE_MATERIAL_CENTRES["SH019"][-1][1]
            free = {
                offset // 3 for offset in range(0, len(altered), 3)
                if source[offset:offset + 3] == b"@@@"
            }
            relocated = []
            for point in sorted(free):
                x, y = point % width, point // width
                mirror_x, mirror_y = 2 * cx - x, 2 * cy - y
                if not (0 <= mirror_x < width and 0 <= mirror_y < height):
                    continue
                mirror = mirror_y * width + mirror_x
                if point < mirror and mirror in free:
                    relocated.extend((point, mirror))
                    if len(relocated) == len(old_pixels):
                        break
            self.assertEqual(len(relocated), len(old_pixels))
            for point in relocated:
                offset = point * 3
                altered[offset:offset + 3] = emitter
            aft.write_bytes(prefix + altered)
            with self.assertRaisesRegex(ValueError, "styled emitter occupancy"):
                verifier.verify_visible_hull(directory, "SH019", set())
            write_views("SH019", "SH019")
            receipt.write_text(receipt.read_text().replace("front\t316\t0", "front\t317\t0"))
            with self.assertRaisesRegex(ValueError, "whole-hull receipt mismatch"):
                verifier.verify_visible_hull(directory, "SH019", set())


if __name__ == "__main__":
    unittest.main()
