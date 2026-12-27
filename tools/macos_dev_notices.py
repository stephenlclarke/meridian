"""Stage original source and dependency notices from the Dev build checkout."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess

from preview12_policy import _notice_location
from preview_release import required_macos_notice_sources


def stage_notices(root, destination):
    recorded = subprocess.check_output([
        "git", "ls-files", "-z", "--cached", "--others", "--exclude-standard",
    ], cwd=root)
    paths = {os.fsdecode(path) for path in recorded.split(b"\0") if path}
    inventory = {}
    dependency_notices = set()
    for relative in paths:
        path = root / relative
        if path.is_symlink() or path.is_file():
            notice = _notice_location(relative)
            if notice is not None:
                inventory[notice] = {"sourcePath": relative}
            if relative.startswith("crates/") and "/notices/" in relative:
                dependency_notices.add(relative)
    for relative in sorted(required_macos_notice_sources(inventory) | dependency_notices):
        path = root / relative
        if path.resolve() != path or not path.is_file():
            raise ValueError(f"Dev source notice must be a regular file in the checkout: {relative}")
        copy = destination / relative
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, copy)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    stage_notices(Path.cwd().resolve(), parser.parse_args().destination)


if __name__ == "__main__":
    main()
