"""Rebuild the Mamanar utility's original native mesh and docking aperture."""
import argparse
from hashlib import sha256
from pathlib import Path
import tomllib

from atomic_asset_output import checked_directory, checked_file, replace_output
from import_station import display_bytes, physical_bytes, port_bytes
from verify_original_stock_inspection import checked_repository, git_bytes

ROOT = Path(__file__).resolve().parents[1]
RESOURCE = "19a177e66093716928947f7246e0b664e4a6ad07:Sources/L337Core/Resources/Ships/SH102.toml"
SOURCE_SHA256 = "5fb83e357b6ea2b4134b77950f678d87aa4a5decf27689f5cf49f4e47db52bbe"


def outputs(raw):
    if sha256(raw).hexdigest() != SOURCE_SHA256:
        raise ValueError("Registered SH102 source digest mismatch")
    ship = tomllib.loads(raw.decode())
    if (ship["id"], ship["name"], ship["catalogue"]["objectKind"]) != ("SH102", "Dhole Haven", "station"):
        raise ValueError("Expected the original Dhole Haven station")
    return {"sh102.mesh": display_bytes(ship), "sh102.physics": physical_bytes(ship), "sh102.port": port_bytes(ship)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = outputs(git_bytes(checked_repository(args.repository), "cat-file", "blob", "--", RESOURCE))
    directory = checked_directory(ROOT / "assets/legacy")
    targets = [(checked_file(directory / name), encoded) for name, encoded in data.items()]
    if args.check:
        if any(not path.is_file() or path.read_bytes() != encoded for path, encoded in targets):
            raise SystemExit("Dhole Haven runtime geometry differs from its registered source")
    else:
        for path, encoded in targets:
            replace_output(path, encoded)


if __name__ == "__main__":
    main()
