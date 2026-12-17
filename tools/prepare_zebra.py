"""Authenticate and pack the original Zebra with source-owned local supports."""

import argparse
from collections import Counter
from fractions import Fraction
import json
from pathlib import Path
import subprocess


import original_hull_encoding as encoding
from original_hull_encoding import json_bytes, pin, require

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets/fleet/sh021"
LEGACY_REVISION = "a11fe16924d87d06021816f9037952afcbac08db"
PINS = {
    "resource.toml": ("Sources/L337Core/Resources/Ships/SH021.toml", "78b8ba0570e4869297e8878c98df5f76503d20136da9e9636309de894ec2394b"),
    "contract.toml": ("docs/fleet-design-v2/ships/SH021.toml", "49908a275fb7e5af7c0715b384e8dcc0a9072e453c94c73826d177fccf3a20ea"),
    "native-source.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/SH021.json", "200d313cb6b0a2c603ce9e51cb778117808f6ab514945cd94a40350c2e657199"),
    "native-export-manifest.json": ("Sources/L337Core/Resources/OriginalFleetShowroomModels/manifest.json", "118b05757dc54096faa15dd79801f38999b87fe9424f1b3513133ead94f71971"),
    "physical.json": ("Sources/L337Core/Resources/OriginalFleetPhysical/SH021.json", "8b912a525dc3c5545fed1d7d47caf40a98183e56388b237174fcbfa62db9b63a"),
    "ownership.json": ("docs/milestones/fleet-physical/creator-ownership-records/SH021.json", "7cfd7a7ded55e219aecadf68c4f80118fd87ede55cccce35e3b3a0cbfedd73e6"),
    "native-candidate-blueprint.json": ("docs/milestones/fleet-physical/SH021-native-candidate-blueprint.json", "7d5c74bb63417ef99bb5ac658d04b817f9d721ff3c04c875a0afaf895cd29b90"),
    "native-candidate-recipe.py": ("docs/milestones/fleet-physical/SH021-native-candidate-recipe.py", "3904dab1b2a6c13c761591da04330248ee36bade478330ff5866e1f62e1c9e72"),
    "native-candidate-tests.py": ("docs/milestones/fleet-physical/SH021-native-candidate-tests.py", "ab874d413bb815c09d93975abdc87c1755955802a53e9b02821a656e748895bf"),
    "LICENSE": ("LICENSE", "033b7058d73f22c3c6b8a5825eb866ca2d67088f3ee94dd5f3e46da59d624766"),
}
DESIGN_SHA = "90942461424c81049c241869ac934058a53ae9f75cd494e9c50bebf10f6313e9"
MANIFEST_SHA = "4477d260f98b0e8eb8b584ae0d30698b795e21331a86a0898c5c9bcdc233b3d2"
SCALE = Fraction(40, 3)
COUNTS = ((1488, 2528, 112), (412, 744, 20))
PIECE_COUNT = 48
MAGIC = b"MSH021V1"
VISUAL_MAGIC = b"SH021VZ1"


def authenticated(inputs):
    resource, ownership, engineering = encoding.authenticate(
        inputs, PINS, hull="SH021", name="Zebra",
        design_sha=DESIGN_SHA, scale=SCALE, speed="34.0",
    )
    proposal=json.loads(inputs["native-candidate-blueprint.json"])
    require(proposal["ship"]=="SH021" and proposal["status"]=="IMPLEMENTED_SOURCE_GENERATOR_UNEXECUTED_NOT_NATIVE_QUALIFIED","Changed separate native proposal status")
    require(proposal["r3ContractSHA256"]==pin(inputs["contract.toml"])["sha256"] and proposal["originalSource"]["sha256"]==DESIGN_SHA, "Changed separate native proposal binding")
    for key,name in (("currentResource","resource.toml"),("componentOwnership","ownership.json"),("recipe","native-candidate-recipe.py"),("tests","native-candidate-tests.py")):
        require(proposal[key]["sha256"]==pin(inputs[name])["sha256"],f"Changed proposal source binding: {name}")
    require(proposal["baseline"]["declaredNativeFaces"]==744 and proposal["baseline"]["limit"]==512 and proposal["baseline"]["installedResourceUnchanged"],"Changed proposed native cap")
    return resource, ownership, engineering


def local_piece_names(parts, variant, model):
    """Keep both freight keels and the two longitudinally distinct cross bridges."""
    ordinary=Counter()
    for part in parts:
        name=part["name"]
        if "/service-well-" in name:
            yield f'{variant}: {name.split("/recess-service-strut-",1)[0]}'
        elif name=="keel cross bridge":
            pts=model["vertices"][part["vertexStart"]:part["vertexStart"]+part["vertexCount"]]
            zs=[p[2] for p in pts]
            require(max(zs)<0 or min(zs)>0,"Keel cross bridge crosses the original centre")
            label=f"{name} ({'aft' if max(zs)<0 else 'forward'})"
            require(ordinary[label]==0,"Duplicate source-local bridge")
            ordinary[label]+=1
            yield label
        else:
            require(ordinary[name]==0,f"Unresolved repeated creator name: {name}")
            ordinary[name]+=1
            yield name
    require(ordinary["keel cross bridge (aft)"]==ordinary["keel cross bridge (forward)"]==1,"Missing original bridge")


def partition(resource, ownership):
    return encoding.partition(resource, ownership, local_piece_names, PIECE_COUNT, "Zebra")


def stage_variant(model, owner, expected, pieces):
    return encoding.stage_variant(model, owner, expected, pieces, palette="ice-blue", scale=SCALE)


def build(inputs):
    resource, owner, engineering = authenticated(inputs)
    supports = partition(resource, owner)
    names = supports[2]
    encoded, bounds = encoding.encode_hull(
        resource, owner, supports, counts=COUNTS, scale=SCALE, palette="ice-blue",
        magic=MAGIC, visual_magic=VISUAL_MAGIC, length=40,
    )
    manifest = {
        "id":"SH021","legacyRevision":LEGACY_REVISION,"originalDesignSHA256":DESIGN_SHA,
        "metresPerSourceUnit":str(SCALE),"axes":"+Z forward, +Y up; original origin",
        "detailed":{"vertices":COUNTS[0][0],"faces":COUNTS[0][1],"components":COUNTS[0][2],"boundsMetres":bounds[:2]},
        "nativeCandidate":{"vertices":COUNTS[1][0],"faces":COUNTS[1][1],"components":COUNTS[1][2],"boundsMetres":bounds[2:],"exactFaceLimit":512},
        "physicalAuthority":{"status":engineering["status"],"dryMassKg":engineering["dryMassKilograms"],"sha256":pin(inputs["physical.json"])["sha256"]},
        "collision":{"pieces":len(names),"roundingMetres":0.02,"scope":"Source-local rounded convex supports; corresponding authored structural parts share a support while separate original well mouths keep separate local supports. Native and ordinary admission pending."},
        "legacyInputs":{n:{"path":p,**pin(inputs[n])} for n,(p,_) in PINS.items()},
        "encoded":{name:pin(data) for name,data in encoded.items()},"sharedTextures":encoding.textures(resource, ROOT),
    }
    manifest["nativeAlternative"]={"status":"IMPLEMENTED_SOURCE_GENERATOR_UNEXECUTED_NOT_NATIVE_QUALIFIED","installedResourceUnchanged":True,"scope":"Separate original 20-part source generator proposal retained; not executed or selected by this port."}
    encoded["MANIFEST.json"] = json_bytes(manifest)
    return encoded


def read_legacy_inputs(repository: Path) -> dict[str, bytes]:
    repo=repository.resolve(strict=True)
    return {
        name:subprocess.check_output(["git","cat-file","blob",f"{LEGACY_REVISION}:{path}"],cwd=repo)
        for name,(path,_) in PINS.items()
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-repo",type=Path)
    parser.add_argument("--check",action="store_true")
    args=parser.parse_args()
    if args.check:
        inputs={name:(ASSETS/name).read_bytes() for name in PINS}
    else:
        if args.legacy_repo is None:
            parser.error("--legacy-repo is required to stage immutable originals")
        inputs=read_legacy_inputs(args.legacy_repo)
    outputs={**inputs,**build(inputs)}
    require(pin(outputs["MANIFEST.json"])["sha256"] == MANIFEST_SHA, "Changed SH021 manifest")
    if args.check:
        for name,blob in outputs.items():
            require((ASSETS/name).read_bytes()==blob,f"Changed SH021 encoded asset: {name}")
    else:
        ASSETS.mkdir(parents=True,exist_ok=True)
        for name,blob in outputs.items():
            (ASSETS/name).write_bytes(blob)
    print(f"SH021 own original geometry and {PIECE_COUNT} local supports verified ({len(outputs)} assets)")


if __name__=="__main__":
    main()
