#!/usr/bin/env python3
"""Verify independent PR76 styled face expectations, not the raw PR87 evidence."""
import argparse
import base64
import csv
import hashlib
import json
from pathlib import Path
import zlib

from verify_joined_material_faces import COLUMNS, HEIGHT, HULLS, TILE, WIDTH, require, source_faces

# Independently evaluated PR76 pale-floor rule for the two original colours.
# Do not import or run the paint implementation when calculating expected values.
WHOLE_HULL_SIZE = (1864, 360)
MIN_MATERIAL_PIXELS = 33
# Independent Mac whole-hull captures at 1e2af7e4, in front/oblique/upper/aft order.
# A tolerance allows small rasterisation differences and retains each hull's colour profile.
POSE_MATERIAL_PIXELS = {
    "SH012": [(47, 0), (670, 0), (1767, 0), (1, 675)],
    "SH019": [(316, 0), (320, 0), (1102, 0), (0, 510)],
}
STYLED = {(116, 191, 204): (100, 175, 188), (185, 235, 217): (100, 150, 132)}

# Significant material centroids in the same independently captured crops.
POSE_MATERIAL_CENTRES = {
    "SH012": [((930, 115), None), ((928, 136), None), ((905, 190), None), (None, (936, 178))],
    "SH019": [((932, 141), None), ((916, 143), None), ((914, 186), None), (None, (932, 135))],
}

# Nonblack pixel count and inclusive bounds of the complete archived hull in each pose.
POSE_SILHOUETTES = {
    "SH012": [(13438, (829, 109, 1028, 229)), (14432, (798, 115, 1025, 229)),
              (24087, (815, 114, 1023, 310)), (13164, (835, 126, 1034, 215))],
    "SH019": [(8748, (851, 131, 1012, 232)), (11170, (825, 134, 1024, 231)),
              (16860, (838, 103, 1027, 304)), (16300, (836, 106, 1027, 224))],
}

MASK_FIXTURE = Path(__file__).with_name("fixtures") / "sable-gazelle-styled-masks.json"
MASK_REFERENCE = json.loads(MASK_FIXTURE.read_text())


def archived_mask(hull, pose, plane):
    return zlib.decompress(base64.b85decode(MASK_REFERENCE["poses"][hull][pose][plane]))


def occupancy_mask(positions, pixel_count):
    mask = bytearray((pixel_count + 7) // 8)
    for point in positions:
        mask[point // 8] |= 1 << (point % 8)
    return int.from_bytes(mask, "little")


def pixel_positions(pixels, colour):
    pattern = bytes(colour)
    positions = []
    offset = pixels.find(pattern)
    while offset >= 0:
        if offset % 3 == 0:
            positions.append(offset // 3)
        offset = pixels.find(pattern, offset + 1)
    return positions


def rgb_text(rgb):
    return ",".join(str(channel) for channel in rgb)


def verify_styled_grid(evidence, hull, faces):
    stem = f"{hull}-styled-material-faces"
    ppm = (evidence / f"{stem}.ppm").read_bytes()
    magic, dimensions, depth, pixels = ppm.split(b"\n", 3)
    require((magic, dimensions, depth) == (b"P6", b"320 256", b"255"), f"{hull}: wrong styled PPM header")
    require(len(pixels) == WIDTH * HEIGHT * 3, f"{hull}: wrong styled PPM byte count")
    with (evidence / f"{stem}.tsv").open(newline="") as stream:
        receipt = list(csv.DictReader(stream, delimiter="\t"))
    require(len(receipt) == len(faces), f"{hull}: incomplete styled face receipt")
    for slot, ((source_face, raw), row) in enumerate(zip(faces, receipt, strict=True)):
        require(raw in STYLED, f"{hull} face {source_face}: unknown original colour")
        styled = STYLED[raw]
        x, y = slot % COLUMNS * TILE + TILE // 2, slot // COLUMNS * TILE + TILE // 2
        offset = (y * WIDTH + x) * 3
        require(row == {"source_face": str(source_face), "x": str(x), "y": str(y), "source_raw_rgb": rgb_text(raw), "styled_expected_rgb": rgb_text(styled), "actual_rgb": rgb_text(styled)}, f"{hull} face {source_face}: styled receipt mismatch")
        require(tuple(pixels[offset:offset + 3]) == styled, f"{hull} face {source_face}: styled GPU colour mismatch")
    return len(faces)


def verify_visible_hull(evidence, hull, seen):
    with (evidence / f"{hull}-styled-visible.tsv").open(newline="") as stream:
        receipt = list(csv.DictReader(stream, delimiter="\t"))
    poses = ["front", "oblique", "upper", "aft"]
    require(len(receipt) == len(poses), f"{hull}: missing styled whole-hull poses")
    totals = [0, 0]
    for pose, row, expected, centres, silhouette in zip(
        poses, receipt, POSE_MATERIAL_PIXELS[hull], POSE_MATERIAL_CENTRES[hull],
        POSE_SILHOUETTES[hull], strict=True
    ):
        magic, dimensions, depth, pixels = (evidence / f"{hull}-{pose}-styled-solid.ppm").read_bytes().split(b"\n", 3)
        width, height = map(int, dimensions.split())
        require(magic == b"P6" and depth == b"255" and (width, height) == WHOLE_HULL_SIZE and len(pixels) == width * height * 3, f"{hull} {pose}: invalid whole-hull PPM")
        digest = hashlib.sha256(pixels).digest()
        require(digest not in seen, f"{hull} {pose}: duplicated whole-hull pose")
        seen.add(digest)
        positions = [pixel_positions(pixels, styled) for styled in STYLED.values()]
        counts = list(map(len, positions))
        require(row == {"pose": pose, "styled_glazing_pixels": str(counts[0]), "styled_emitter_pixels": str(counts[1])}, f"{hull} {pose}: styled whole-hull receipt mismatch")
        require(
            all(abs(actual - reference) <= max(4, reference // 5)
                for actual, reference in zip(counts, expected, strict=True)),
            f"{hull} {pose}: styled material coverage differs from the archived hull profile",
        )
        for visible, centre in zip(positions, centres, strict=True):
            if centre is None:
                continue
            x = sum(point % width for point in visible) / len(visible)
            y = sum(point // width for point in visible) / len(visible)
            require(
                abs(x - centre[0]) <= 6 and abs(y - centre[1]) <= 6,
                f"{hull} {pose}: styled material position differs from the archived pose",
            )
        expected_coverage, expected_bounds = silhouette
        body = [offset // 3 for offset in range(0, len(pixels), 3)
                if pixels[offset:offset + 3] != b"\0\0\0"]
        require(
            abs(len(body) - expected_coverage) <= expected_coverage // 5,
            f"{hull} {pose}: whole-hull silhouette coverage differs from the archived pose",
        )
        xs, ys = [point % width for point in body], [point // width for point in body]
        bounds = (min(xs), min(ys), max(xs), max(ys))
        require(
            all(abs(actual - expected) <= 6 for actual, expected in zip(bounds, expected_bounds, strict=True)),
            f"{hull} {pose}: whole-hull silhouette bounds differ from the archived pose",
        )
        actual_mask = occupancy_mask(body, width * height)
        expected_mask = int.from_bytes(archived_mask(hull, pose, "silhouette"), "little")
        intersection = (actual_mask & expected_mask).bit_count()
        union = (actual_mask | expected_mask).bit_count()
        require(
            intersection * 10 >= union * 9,
            f"{hull} {pose}: whole-hull occupancy differs from the archived silhouette",
        )
        for plane, visible, centre in zip(("glazing", "emitter"), positions, centres, strict=True):
            if centre is None:
                continue
            actual_material = occupancy_mask(visible, width * height)
            archived_material = int.from_bytes(archived_mask(hull, pose, plane), "little")
            # Tolerate rasterisation differences at thin material boundaries.
            require(
                (actual_material & archived_material).bit_count() * 100
                >= (actual_material | archived_material).bit_count() * 65,
                f"{hull} {pose}: styled {plane} occupancy differs from the archived material",
            )
        totals = [a + b for a, b in zip(totals, counts, strict=True)]
    require(all(count >= MIN_MATERIAL_PIXELS for count in totals), f"{hull}: insufficient styled material in actual hull poses")
    return totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence", type=Path, help="Actual combined production styled Metal grid; omit for source-only expectations")
    parser.add_argument("--cache-evidence", type=Path, help="Styled cache directory including actual whole-hull material visibility captures")
    args = parser.parse_args()
    report = {}
    seen = set()
    for hull in HULLS:
        faces, source_sha, visual_sha = source_faces(hull)
        require(all(raw in STYLED for _, raw in faces), f"{hull}: original material policy changed")
        report[hull] = {"sourceSha256": source_sha, "visualSha256": visual_sha, "styledFaceCount": len(faces), "colours": [{"raw": raw, "styled": STYLED[raw], "faces": sum(colour == raw for _, colour in faces)} for raw in STYLED]}
        if args.evidence:
            report[hull]["verifiedStyledGpuFaces"] = verify_styled_grid(args.evidence, hull, faces)
        if args.cache_evidence:
            report[hull]["visibleStyledPixels"] = verify_visible_hull(args.cache_evidence, hull, seen)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
