"""Build the stock Mule inspection package from its registered artwork and 34-piece map."""
import argparse
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import tomllib

from atomic_asset_output import replace_output

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "assets/fleet/sh001"
OUTPUT = ROOT / "integration/sh001-mule/MULE-STUDIO.json"
MANIFEST_SHA256 = "c246a0d1fb93f61a0d8bf824124ef9584ea250b7d8594096a618fae9ff1ec451"


def checked(name, digest):
    data = (ART / name).read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("Changed Mule source: " + name)
    return data


def definition():
    manifest = json.loads(checked("MANIFEST.json", MANIFEST_SHA256))
    inputs = manifest["files"]

    def source(name):
        return checked(name, inputs[name]["sha256"])

    resource = tomllib.loads(source("resource.toml").decode())
    original = tomllib.loads(source("original-design.toml").decode())
    detail, native = resource["design"], resource["nativeDesign"]
    if detail != original["design"] or native != original["nativeDesign"] or detail["materials"] != native["materials"]:
        raise ValueError("Mule registration and artwork disagree")
    groups = source("source-piece-membership.bin")
    split = len(detail["vertices"])
    if len(groups) != split + len(native["vertices"]):
        raise ValueError("Mule membership does not cover both meshes")
    scale = Fraction(manifest["scaleNumerator"], manifest["scaleDenominator"])
    physical = json.loads(source("physical.json"))
    physical_scale = Fraction(physical["metresPerSourceUnitExact"])
    if physical_scale.as_integer_ratio() != scale.as_integer_ratio():
        raise ValueError("Mule calibration differs from its source budget")

    def mesh(model, membership):
        return {"vertices": model["vertices"], "triangles": model["faces"], "groups": list(membership)}

    materials = []
    for material in detail["materials"]:
        r, g, b, alpha = material["colour"].to_bytes(4, "big")
        materials.append({"name": material["name"], "rgb": [r, g, b], "alpha": alpha, "emissive": material["emissive"]})
    assets = [texture["asset"] for texture in detail["textures"]]
    textures = [{"texture": assets[face["texture"]], "uv": face["uv"]} for face in detail["faceTextures"]]
    return {"schema": 2, "id": resource["id"], "name": resource["name"], "metresPerUnit": float(scale), "roundingMetres": .02,
                "detail": mesh(detail, groups[:split]), "native": mesh(native, groups[split:]), "materials": materials,
                "faceMaterials": detail["faceMaterials"], "nativeFaceMaterials": native["faceMaterials"], "faceTextures": textures,
                "engineering": None, "flight": {"maxSpeed": None}, "clearances": [],
                "provenance": {"sourceManifest": "assets/fleet/sh001/MANIFEST.json", "manifestSHA256": MANIFEST_SHA256,
                                "revision": manifest["sourceRevision"], "metresPerUnitExact": str(scale),
                                "originalDesignSHA256": inputs["original-design.toml"]["sha256"],
                                "sourceResourceSHA256": inputs["resource.toml"]["sha256"], "license": source("LICENSE").decode()}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = (json.dumps(definition(), separators=(",", ":"), allow_nan=False) + "\n").encode()
    if args.check:
        if OUTPUT.read_bytes() != data:
            raise ValueError("Changed Mule stock inspection package")
    else:
        replace_output(OUTPUT, data)


if __name__ == "__main__":
    main()
