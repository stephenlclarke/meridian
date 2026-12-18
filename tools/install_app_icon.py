"""Add the project icon to an unsigned Meridian macOS app bundle."""

import argparse
import plistlib
from pathlib import Path

from atomic_asset_output import replace_output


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
    original = plist.read_bytes()
    info = plistlib.loads(original)
    if not isinstance(info, dict):
        raise ValueError("Expected an app bundle plist dictionary")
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

    info["CFBundleIconFile"] = ICON.name
    fmt = plistlib.FMT_BINARY if original.startswith(b"bplist00") else plistlib.FMT_XML
    updated = plistlib.dumps(info, fmt=fmt)
    resources.mkdir(exist_ok=True)
    replace_output(icon, ICON.read_bytes())
    icon.chmod(0o644)
    replace_output(plist, updated)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    args = parser.parse_args()
    try:
        install(args.app)
    except (OSError, ValueError, plistlib.InvalidFileException) as error:
        parser.exit(1, f"{error}\n")
