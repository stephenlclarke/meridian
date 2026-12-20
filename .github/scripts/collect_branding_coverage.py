"""Collect Sonar's native renderer coverage from the existing Medusa raster test."""

import argparse
from collections import Counter
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets/branding/raster.cpp"


def llvm_tool(name, directory):
    if directory is not None:
        path = directory.resolve() / name
    elif sys.platform == "darwin":
        path = Path(subprocess.check_output(["xcrun", "--find", name], text=True).strip())
    else:
        path = Path(shutil.which(name) or name)
    if not path.is_file():
        raise SystemExit(f"LLVM tool is unavailable: {name}")
    return path.absolute()


def raster_counts(lcov):
    lines, branches, covered_branches = {}, Counter(), Counter()
    active = False
    for line in lcov.splitlines():
        key, _, values = line.partition(":")
        if key == "SF":
            active = Path(values).resolve() == SOURCE
        elif key == "end_of_record":
            active = False
        elif active and key == "DA":
            number, hits, *_ = values.split(",")
            lines[int(number)] = int(hits) > 0
        elif active and key == "BRDA":
            number, _, _, hits = values.split(",")
            branches[int(number)] += 1
            covered_branches[int(number)] += hits != "-" and int(hits) > 0
    if not any(lines.values()):
        raise SystemExit(f"No executed lines recorded for {SOURCE.relative_to(ROOT)}")
    return lines, branches, covered_branches


def write_report(lcov, destination):
    lines, branches, covered_branches = raster_counts(lcov)
    report = ET.Element("coverage", version="1")
    file = ET.SubElement(report, "file", path=SOURCE.relative_to(ROOT).as_posix())
    for number, covered in sorted(lines.items()):
        line = ET.SubElement(file, "lineToCover", lineNumber=str(number), covered=str(covered).lower())
        if branches[number]:
            line.set("branchesToCover", str(branches[number]))
            line.set("coveredBranches", str(covered_branches[number]))
    destination.parent.mkdir(parents=True, exist_ok=True)
    ET.ElementTree(report).write(destination, encoding="utf-8", xml_declaration=True)
    print(f"Medusa raster exercised {sum(lines.values())}/{len(lines)} executable lines.")


def collect(destination, llvm_bin):
    compiler = llvm_tool("clang++", llvm_bin)
    profdata = llvm_tool("llvm-profdata", llvm_bin)
    cov = llvm_tool("llvm-cov", llvm_bin)
    with tempfile.TemporaryDirectory(prefix="meridian-raster-coverage-") as scratch:
        work = Path(scratch)
        env = dict(os.environ, MERIDIAN_BRANDING_CLANGXX=str(compiler), MERIDIAN_BRANDING_COVERAGE_DIR=scratch,
                   LLVM_PROFILE_FILE=str(work / "raster-%p-%m.profraw"))
        if sys.platform == "darwin" and "SDKROOT" not in env:
            env["SDKROOT"] = subprocess.check_output(["xcrun", "--sdk", "macosx", "--show-sdk-path"], text=True).strip()
        subprocess.run([
            sys.executable, "-B", "-m", "unittest", "discover", "-s", "tools", "-p", "test_medusa_branding.py",
            "-k", "test_native_renderer_and_verified_output_publication", "-v",
        ], env=env, cwd=ROOT, check=True)
        profiles = sorted(work.glob("raster-*.profraw"))
        if not profiles:
            raise SystemExit("The native renderer test produced no LLVM profiles.")
        profile = work / "raster.profdata"
        subprocess.run([profdata, "merge", "-sparse", *profiles, "-o", profile], check=True)
        lcov = subprocess.check_output([
            cov, "export", work / "raster.instrumented", "-instr-profile", profile, "-format=lcov",
        ], cwd=ROOT, text=True)
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.with_name(f"{destination.stem}-llvm.lcov").write_text(lcov, encoding="utf-8")
        write_report(lcov, destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ROOT / "coverage/branding-sonar.xml")
    parser.add_argument("--llvm-bin", type=Path, help="Directory containing the matching Clang and LLVM tools.")
    args = parser.parse_args()
    collect(args.output, args.llvm_bin)
