"""Add the project icon to an unsigned Meridian macOS app bundle."""

import argparse
import plistlib
import shutil
from pathlib import Path


ICON = (
    Path(__file__).resolve().parents[1]
    / "crates/meridian-desktop/assets/branding/meridian.icns"
)


def install(app):
    contents = app / "Contents"
    if app.suffix != ".app" or app.is_symlink() or contents.is_symlink():
        raise ValueError("Expected a Meridian .app bundle directory")
    if (contents / "_CodeSignature").exists():
        raise ValueError("Install the icon on the staging bundle before signing")

    plist = contents / "Info.plist"
    resources = contents / "Resources"
    icon = resources / ICON.name
    if any(path.is_symlink() for path in (plist, resources, icon)):
        raise ValueError("Expected the plist and icon resources inside the bundle")
    with plist.open("rb") as stream:
        info = plistlib.load(stream)
    executable = info.get("CFBundleExecutable")
    if info.get("CFBundlePackageType") != "APPL" or executable not in (
        "meridian-desktop", "LaunchMeridian", "LaunchMedusa"
    ):
        raise ValueError("Expected the Meridian desktop app executable")
    binaries = contents / "MacOS"
    if not (binaries / executable).is_file():
        raise ValueError("Meridian bundle executable is missing")
    if executable != "meridian-desktop" and not (binaries / "Meridian").is_file():
        raise ValueError("Meridian game executable is missing behind its launcher")

    resources.mkdir(exist_ok=True)
    shutil.copyfile(ICON, icon)
    info["CFBundleIconFile"] = ICON.name
    with plist.open("wb") as stream:
        plistlib.dump(info, stream)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    args = parser.parse_args()
    try:
        install(args.app)
    except (OSError, ValueError, plistlib.InvalidFileException) as error:
        parser.exit(1, f"{error}\n")
