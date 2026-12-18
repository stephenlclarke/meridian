"""Source component checks and byte encoding for SH010, SH021 and SH022."""
import argparse
from decimal import Decimal
from fractions import Fraction
import hashlib
import itertools
import json
import math
from pathlib import Path
import re
import struct
import tomllib

from encode_goshawk_visual import encode_model
from import_goshawk_envelope_source import components
from verify_original_stock_inspection import checked_repository, git_bytes

TEXTURE_SOURCE_SHA = "96c4c9699b81f50be5a8aefeeca74a6e4870e0bb981d1cd33a9ff2921cd2bd3c"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def pin(raw):
    return {"bytes": len(raw), "sha256": hashlib.sha256(raw).hexdigest()}


def json_bytes(value):
    return (json.dumps(value, indent=2, allow_nan=False) + "\n").encode()


def authenticate(inputs, pins, *, hull, name, design_sha, scale, speed):
    for source, (_, expected) in pins.items():
        require(pin(inputs[source])["sha256"] == expected, f"Changed {hull} source: {source}")
    resource = tomllib.loads(inputs["resource.toml"].decode(), parse_float=Decimal)
    contract = tomllib.loads(inputs["contract.toml"].decode(), parse_float=Decimal)
    export = json.loads(inputs["native-source.json"], parse_float=Decimal)
    engineering = json.loads(inputs["physical.json"])
    ownership = json.loads(inputs["ownership.json"])
    index = json.loads(inputs["native-export-manifest.json"])
    require(all(record["id"] == hull for record in (resource, contract, export, engineering, ownership)),
            f"Wrong {hull} identity")
    require(resource["name"] == contract["name"] == name, "Changed hull name")
    info = contract["source"]
    require(info["geometryFile"] == export["sourcePath"] == f"replacement-hulls/{hull}-design.toml",
            "Changed original design path")
    require(info["geometrySHA256"] == export["sourceSHA256"] == engineering["detailedSourceSHA256"]
            == ownership["geometrySHA256"] == design_sha, "Changed original design pin")
    require(engineering["contractSHA256"] == ownership["contractSHA256"] == pin(inputs["contract.toml"])["sha256"],
            "Changed engineering design binding")
    require(engineering["componentSourceSHA256"] == pin(inputs["ownership.json"])["sha256"],
            "Changed creator component binding")
    require(Fraction(engineering["metresPerSourceUnitExact"]) == scale and engineering["sourceOriginUnchanged"],
            "Changed adopted calibration")
    require(resource["nativeDesign"] == export["nativeDesign"], "Original native display and resource disagree")
    expected = {
        "id": hull, "file": f"{hull}.json", "sourcePath": info["geometryFile"], "sourceSHA256": design_sha,
        **pin(inputs["native-source.json"]),
    }
    require([row for row in index["models"] if row["id"] == hull] == [expected],
            f"{hull} native exporter does not bind the original")
    require(contract["geometry"]["nativeFaceLimit"] == 512, "Changed native qualification limit")
    require(contract["performance"]["maxSpeed"] == Decimal(speed), "Changed authored speed")
    return resource, ownership, engineering


def partition(resource, ownership, local_piece_names, piece_count, hull):
    slots = {}
    tables = []
    for model, variant in (("design","detailed"),("nativeDesign","nativeCandidate")):
        parts = ownership["models"][model]["parts"]
        memberships = {}
        for part, name in zip(parts, local_piece_names(parts,variant,resource[model]), strict=True):
            piece = slots.setdefault(name,len(slots))
            start, count = part["vertexStart"], part["vertexCount"]
            require(all(v not in memberships for v in range(start,start+count)), "Overlapping original component")
            memberships.update((v,piece) for v in range(start,start+count))
        tables.append(memberships)
    require(len(slots) == piece_count, f"Changed {hull} local support count")
    return *tables,list(slots)


def stage_variant(model, owner, expected, pieces, *, palette, scale):
    vertex_count, face_count, component_count = expected
    vertices, faces = model["vertices"], model["faces"]
    require((len(vertices),len(faces),len(owner["parts"])) == expected, "Changed source topology")
    require(set(pieces) == set(range(vertex_count)), "Unassigned source vertices")
    require(model["paletteName"] == palette and model["license"] == model["appearanceLicense"] == "MIT", "Changed original appearance")
    calibrated = [tuple(float(Fraction(x)*scale) for x in point) for point in vertices]
    require(all(len(p)==3 and all(math.isfinite(x) for x in p) for p in calibrated), "Invalid calibrated source")
    require(all(len(f)==3 and len(set(f))==3 and all(type(i) is int and 0<=i<vertex_count for i in f) for f in faces), "Invalid face")
    require(all(len({pieces[i] for i in f})==1 for f in faces), "A triangle crosses local supports")
    groups = components(model)
    require(len(groups)==component_count, "Changed original connected components")
    records = []
    cursor = 0
    for index,(group,original) in enumerate(zip(groups,owner["parts"],strict=True)):
        start,count = original["vertexStart"],original["vertexCount"]
        first_face,face_len = original["faceStart"],original["faceCount"]
        require(original["index"]==index and group==list(range(start,start+count)), "Creator vertex partition mismatch")
        require(first_face==cursor and all(start<=v<start+count for f in faces[first_face:first_face+face_len] for v in f), "Creator face partition mismatch")
        cursor += face_len
        require(len({pieces[i] for i in group})==1, "Creator component split")
        runs = [{"material": key,"faces":sum(1 for _ in run)} for key,run in itertools.groupby(model["faceMaterials"][first_face:cursor])]
        require(runs==original["exactMaterialRuns"], "Creator material run mismatch")
        records.append({"component":index,"name":original["name"],"startVertex":start,"vertexCount":count,
                        "startFace":first_face,"faceCount":face_len,"piece":pieces[start]})
    require(cursor==face_count,"Unassigned source faces")
    return calibrated,faces,records


def textures(resource, root):
    raw = (root/"assets/fleet/sh001/TEXTURE-SOURCE.json").read_bytes()
    require(pin(raw)["sha256"]==TEXTURE_SOURCE_SHA,"Changed shared texture manifest")
    by_id = {asset["id"]:asset for asset in json.loads(raw)["assets"]}
    result = {}
    for texture in resource["design"]["textures"]:
        row = by_id[texture["asset"]]
        name = row["rgbaFile"]
        path = f"assets/fleet/sh001/{name}"
        expected = {"bytes":row["width"]*row["height"]*4,"sha256":row["rgbaSHA256"]}
        require(pin((root/path).read_bytes())==expected,f"Changed original texture: {path}")
        result[path] = {**expected,"source":f"Sources/L337Core/Resources/OriginalShipTextures/{name}","license":row["license"]}
    return result


def encode_hull(resource, owner, supports, *, counts, scale, palette, magic, visual_magic, length):
    detail_pieces, native_pieces, names = supports
    detailed,native = (stage_variant(resource[key],owner["models"][key], expected, table, palette=palette, scale=scale)
                       for key,expected,table in (("design",counts[0],detail_pieces),("nativeDesign",counts[1],native_pieces)))
    vertices = bytearray(struct.pack("<8sII",magic,counts[0][0],counts[1][0]))
    faces = bytearray()
    memberships = bytearray()
    for (points,triangles,_),table,offset in ((detailed,detail_pieces,0),(native,native_pieces,counts[0][0])):
        vertices.extend(b"".join(struct.pack("<3d",*p) for p in points))
        faces.extend(b"".join(struct.pack("<3I",*(i+offset for i in f)) for f in triangles))
        memberships.extend(table[i] for i in range(len(points)))
    encoded = {
        "source.vertices":bytes(vertices),
        "source-triangles.bin":bytes(faces),
        "source-piece-membership.bin":bytes(memberships),
        "COMPONENT-PIECES.json":json_bytes({"pieces":names,"detailed":detailed[2],"nativeCandidate":native[2]}),
    }
    encoded["visual.bin"] = encode_model(dict(resource["design"],vertices=detailed[0]),vertices,faces,magic,
                                        (counts[0][0],counts[1][0],counts[0][1]),visual_magic)
    bounds = [[fn(axis) for axis in zip(*v)] for v in (detailed[0],native[0]) for fn in (min,max)]
    require(abs(bounds[1][2]-bounds[0][2] - length)<1e-12,"Changed adopted engineering geometry span")
    return encoded, bounds


def source_manifest(encoded, bounds, *, hull, revision, design_sha, scale, counts, piece_count,
                    physical_authority, legacy_inputs, shared_textures):
    fields = ("vertices", "faces", "components")
    detailed = dict(zip(fields, counts[0], strict=True), boundsMetres=bounds[:2])
    native = dict(zip(fields, counts[1], strict=True), boundsMetres=bounds[2:], exactFaceLimit=512)
    return {
        "id": hull,
        "legacyRevision": revision,
        "originalDesignSHA256": design_sha,
        "metresPerSourceUnit": str(scale),
        "axes": "+Z forward, +Y up; original origin",
        "detailed": detailed,
        "nativeCandidate": native,
        "physicalAuthority": physical_authority,
        "collision": {
            "pieces": piece_count,
            "roundingMetres": 0.02,
            "scope": (
                "Source-local rounded convex supports; corresponding authored structural parts share a "
                "support while separate original well mouths keep separate local supports. Native and "
                "ordinary admission pending."
            ),
        },
        "legacyInputs": legacy_inputs,
        "encoded": {name: pin(data) for name, data in encoded.items()},
        "sharedTextures": shared_textures,
    }


def run_original_source_cli(description, assets, pins, build, *, hull, revision, manifest_sha, piece_count):
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("--legacy-repo", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.check:
        inputs = {name: (assets / name).read_bytes() for name in pins}
    else:
        if args.legacy_repo is None:
            parser.error("--legacy-repo is required to stage immutable originals")
        require(re.fullmatch(r"[0-9a-f]{40}", revision) is not None,
                "Use an immutable source commit")
        repository = checked_repository(args.legacy_repo)
        inputs = {
            name: git_bytes(repository, "--no-lazy-fetch", "cat-file", "blob", "--", f"{revision}:{path}")
            for name, (path, _) in pins.items()
        }
    outputs = {**inputs, **build(inputs)}
    require(pin(outputs["MANIFEST.json"])["sha256"] == manifest_sha, f"Changed {hull} manifest")
    if args.check:
        for name, blob in outputs.items():
            require((assets / name).read_bytes() == blob, f"Changed {hull} encoded asset: {name}")
    else:
        assets.mkdir(parents=True, exist_ok=True)
        for name, blob in outputs.items():
            (assets / name).write_bytes(blob)
    print(f"{hull} own original geometry and {piece_count} local supports verified ({len(outputs)} assets)")
