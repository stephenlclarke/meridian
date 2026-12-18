"""Compare a stock inspection archive to its immutable L337 and Meridian Git inputs."""
import argparse
from fractions import Fraction
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tomllib


LEGACY_REVISION = "d03f1b4ecfd7588bb6b27763e31c230ebe1fbf5a"


MERIDIAN_REPO = Path(__file__).resolve().parents[1]
GROUP_SOURCES = {
    "SH038": {
        "meridianRevision": "92cdee004accf6f8f1d6b27671391e3aa8391502",
        "path": "integration/sh038-vulture-mk2/ORIGINAL-ARCHIVE-CANDIDATE.json",
        "sha256": "830146297942971a87cef9c9d8527f15c48ccd1ecdd87d16b5c2b39ae1fcf208",
    },
    "SH039": {
        "meridianRevision": "3059eb7b9a4bb938ec999c4e6fd5df0b0a8b97db",
        "path": "integration/sh039-vulture-mk3/VULTURE-MK3-ORIGINAL-STUDIO.json",
        "sha256": "10f3bdab6409ab73c7603966b506893d7534b2fe1917f4428f283c334b879fc8",
    },
}
PACKAGE_PATHS = {
    "SH038": MERIDIAN_REPO / "integration/sh038-vulture-mk-ii/ORIGINAL-INSPECTION.json",
    "SH039": MERIDIAN_REPO / "integration/sh039-vulture-mk-iii/ORIGINAL-INSPECTION.json",
}
LEGACY_PATHS = {
    identity: {
        "resource": f"Sources/L337Core/Resources/Ships/{identity}.toml",
        "native": f"Sources/L337Core/Resources/OriginalFleetShowroomModels/{identity}.json",
        "ownership": f"docs/milestones/fleet-physical/distinct-creator-ownership-records/{identity}.json",
        "engineering": f"Sources/L337Core/Resources/OriginalFleetPhysical/{identity}.json",
        "contract": f"docs/fleet-design-v2/ships/{identity}.toml",
        "license": "LICENSE",
    }
    for identity in PACKAGE_PATHS
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git_bytes(directory, *arguments):
    # Do not inherit repository selectors, alternate object stores, Git config
    # injection or replacement-ref settings from the invoking environment.
    environment = {key: value for key, value in os.environ.items() if not key.upper().startswith("GIT_")}
    # Archive verification uses the selected local objects, including in partial clones.
    environment["GIT_ALLOW_PROTOCOL"] = ""
    environment["GIT_NO_LAZY_FETCH"] = "1"
    return subprocess.check_output(["git", "--no-replace-objects", *arguments], cwd=directory,
                                   env=environment, stderr=subprocess.PIPE)


def read_group_archive(identity):
    pin = GROUP_SOURCES[identity]
    blob = f"{pin['meridianRevision']}:{pin['path']}"
    try:
        data = git_bytes(MERIDIAN_REPO, "cat-file", "blob", "--", blob)
    except subprocess.CalledProcessError:
        # Squash merges carry the original archive bytes without its authoring commit.
        data = git_bytes(MERIDIAN_REPO, "cat-file", "blob", "--", f"HEAD:{pin['path']}")
    require(hashlib.sha256(data).hexdigest() == pin["sha256"], "Meridian group archive hash mismatch")
    return json.loads(data)


def selected_package(package_path):
    selected = Path(package_path).absolute()
    require(".." not in selected.parts, "Invalid stock package path")
    for identity, canonical in PACKAGE_PATHS.items():
        if selected == canonical:
            require(canonical.is_file() and not canonical.is_symlink()
                    and canonical.resolve(strict=True) == canonical, "Stock package path redirects or is missing")
            return identity, canonical
    raise ValueError("Choose a bundled stock inspection package")


def checked_repository(repository):
    directory = Path(repository).resolve(strict=True)
    require(directory.is_dir(), "Legacy repository must be a directory")
    # The selected local clone is a working directory, never a Git option.
    # An empty prefix is insufficient: Git also reports it inside metadata.
    try:
        bare = git_bytes(directory, "rev-parse", "--is-bare-repository").strip()
        require(bare in (b"true", b"false"), "Unexpected legacy repository type")
        flag = "--absolute-git-dir" if bare == b"true" else "--show-toplevel"
        reported = git_bytes(directory, "rev-parse", flag)
        require(reported.endswith(b"\n"), "Missing Git repository path terminator")
        # On POSIX a CR or LF before the final LF may be part of the path.
        terminator = b"\r\n" if os.name == "nt" and reported.endswith(b"\r\n") else b"\n"
        root = Path(os.fsdecode(reported.removesuffix(terminator))).resolve(strict=True)
    except (subprocess.CalledProcessError, OSError) as error:
        raise ValueError("Choose the root of the legacy repository") from error
    require(root == directory, "Choose the root of the legacy repository")
    return directory


def verify_package(package, identity, repository):
    provenance = package["provenance"]
    require(identity in PACKAGE_PATHS and package["id"] == identity, "Invalid stock identity")
    require(provenance["legacyRevision"] == LEGACY_REVISION, "Unexpected legacy revision")
    pin = GROUP_SOURCES.get(identity)
    require(pin is not None and provenance.get("groupSource") == pin, "Unexpected Meridian group source")
    archive = read_group_archive(identity)
    require(archive["id"] == identity, "Meridian group archive identity mismatch")
    for level in ("detail", "native"):
        groups = package[level]["groups"]
        require(isinstance(groups, list) and all(type(group) is int for group in groups)
                and groups == archive[level]["groups"], f"Changed {level} group membership")
    paths = LEGACY_PATHS[identity]
    directory = checked_repository(repository)
    raw = {}
    for key, path in paths.items():
        content = git_bytes(directory, "cat-file", "blob", "--", f"{LEGACY_REVISION}:{path}")
        pin = provenance["sourceFiles"][key]
        require(pin == {"path": path, "sha256": hashlib.sha256(content).hexdigest()},
                f"Source mismatch for {path}")
        raw[key] = content
    resource = tomllib.loads(raw["resource"].decode())
    contract = tomllib.loads(raw["contract"].decode())
    native = json.loads(raw["native"])
    physical = json.loads(raw["engineering"])
    authors = json.loads(raw["ownership"])
    require(all(source["id"] == identity for source in (resource, contract, native, physical, authors))
            and package["name"] == resource["name"] == contract["name"], "Source identity mismatch")
    require(native["sourceSHA256"] == physical["detailedSourceSHA256"] == authors["geometrySHA256"]
            == contract["source"]["geometrySHA256"] == provenance["geometrySHA256"],
            "Geometry binding mismatch")
    require(raw["license"].decode() == provenance["license"], "Source notice mismatch")
    require(resource["nativeDesign"] == native["nativeDesign"], "Archived native mesh mismatch")
    require(package["engineering"] is None and package["flight"]["maxSpeed"] is None
            and not package["clearances"] and package["schema"] == 2, "Expected an inspection archive")
    require(package["metresPerUnit"] == float(Fraction(physical["metresPerSourceUnitExact"])),
            "Original scale mismatch")
    for level, source_name, material_key in (("detail", "design", "faceMaterials"),
                                              ("native", "nativeDesign", "nativeFaceMaterials")):
        source = resource[source_name]
        mesh = package[level]
        require(mesh["vertices"] == source["vertices"] and mesh["triangles"] == source["faces"],
                f"Changed {level} geometry")
        require(package[material_key] == source["faceMaterials"], f"Changed {level} materials")
        require(source["license"] == source["appearanceLicense"] == "MIT"
                and not source.get("textures") and not source.get("faceTextures"),
                f"Unexpected {level} appearance")
        materials = [{"name": item["name"], "rgb": [(item["colour"] >> s) & 255 for s in (24, 16, 8)],
                      "alpha": item["colour"] & 255, "emissive": item["emissive"]}
                     for item in source["materials"]]
        require(materials == package["materials"], f"Changed {level} palette")
    print(f"{identity} matches all six original inputs, both meshes, both material streams and both Meridian group arrays.")


def verify(package_path, repository):
    identity, canonical = selected_package(package_path)
    verify_package(json.loads(canonical.read_bytes()), identity, repository)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("legacy_repository", type=Path)
    args = parser.parse_args(argv)
    verify(args.package, args.legacy_repository)


if __name__ == "__main__":
    main()
