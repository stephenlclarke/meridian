"""Stage original source and dependency notices from the Dev build checkout."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess

from preview12_policy import AUDIO_NOTICE_LOCATIONS, MISSION_NOTICE_LOCATIONS, _notice_location
from preview_release import required_macos_notice_sources


def git_paths(root, *arguments):
    recorded = subprocess.check_output(["git", *arguments], cwd=root)
    return {os.fsdecode(path) for path in recorded.split(b"\0") if path}


def stage_notices(root, destination):
    tracked = git_paths(root, "ls-files", "-z", "--cached") | git_paths(root, "ls-tree", "-rz", "--name-only", "HEAD")
    new_fleet = git_paths(root, "ls-files", "-z", "--others", "--exclude-standard", "--", "assets/fleet")
    inventory = {}
    for relative in tracked | new_fleet:
        notice = _notice_location(relative, modern_release=True)
        if notice is not None:
            inventory[notice] = {"sourcePath": relative}
    dependency_notices = {relative for relative in tracked
                          if relative.startswith("crates/") and "/notices/" in relative}
    mandatory = AUDIO_NOTICE_LOCATIONS.keys() | MISSION_NOTICE_LOCATIONS.keys()
    required = sorted(required_macos_notice_sources(inventory) | dependency_notices | mandatory)
    for relative in required:
        path = root / relative
        if path.resolve() != path or not path.is_file():
            raise ValueError(f"Dev source notice must be a regular file in the checkout: {relative}")
    for relative in required:
        copy = destination / relative
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root / relative, copy)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    stage_notices(Path.cwd().resolve(), parser.parse_args().destination)


if __name__ == "__main__":
    main()
