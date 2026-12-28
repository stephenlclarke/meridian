"""Record and verify the commit and measured files moved between macOS runners."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from xml.sax.saxutils import escape

from coverage_workspace import ROOT, workspace_path


REPORTS = (
    "lcov.info",
    "clippy.json",
    "python.xml",
    "hull-studio.lcov",
    "branding-sonar.xml",
    "studio-smoke.xml",
)


def report_digests(root):
    digests = {}
    for name in REPORTS:
        path = workspace_path(Path("coverage") / name, root)
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"Missing measured coverage file: {name}")
        with path.open("rb") as stream:
            digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
    return digests


def rebind_paths(origin, target, root):
    for name in REPORTS:
        path = workspace_path(Path("coverage") / name, root)
        original = path.read_text(encoding="utf-8")
        before, after = origin, target
        if path.suffix == ".json":
            before, after = (json.dumps(value, ensure_ascii=False)[1:-1] for value in (before, after))
        elif path.suffix == ".xml":
            before, after = map(escape, (before, after))
            original = original.replace(f"<source>{before}</source>", f"<source>{after}</source>")
        path.write_text(original.replace(f"{before}/", f"{after}/"), encoding="utf-8")


def process(mode, revision, root):
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    if head != revision:
        raise ValueError("Coverage evidence must match the checked out revision")
    path = workspace_path("coverage/ci-evidence.json", root)
    digests = report_digests(root)
    if mode == "record":
        data = {"revision": revision, "checkout": str(root), "reports": digests}
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        return

    data = json.loads(path.read_text(encoding="utf-8"))
    origin = data.get("checkout")
    if data.get("revision") != revision or data.get("reports") != digests:
        raise ValueError("Coverage files do not match the recorded revision and hashes")
    if not isinstance(origin, str) or not Path(origin).is_absolute() or origin == "/":
        raise ValueError("Coverage evidence has no valid originating checkout")
    if mode == "rebind" and origin != str(root):
        rebind_paths(origin, str(root), root)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("record", "verify", "rebind"))
    parser.add_argument("revision")
    args = parser.parse_args()
    process(args.mode, args.revision, ROOT)


if __name__ == "__main__":
    main()
