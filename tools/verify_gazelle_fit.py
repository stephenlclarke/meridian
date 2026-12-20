"""Independent, positive separating-plane and SH028 contact evidence for SH019."""

import argparse
import json
import struct

from prepare_gazelle import ASSETS, ROOT, COUNTS, SUPPORT_COUNTS, PIECE_COUNT, MANIFEST_SHA, json_bytes, require

from original_hull_station_fit import clearance_witness, pinned, same_witness, station_witness

SOURCE_VERTICES = "source.vertices"
SUPPORT_VERTICES = "support.vertices"

DESTINATION = ROOT / "integration/sh019-gazelle/FIT-WITNESS.json"


def read_source(folder=ASSETS):
    source = json.loads(pinned(folder / "MANIFEST.json", MANIFEST_SHA))
    require(source["id"]=="SH019", "Wrong source identity")
    enc = source["encoded"]
    raw = {name:pinned(folder/name,enc[name]["sha256"]) for name in (
        SOURCE_VERTICES,"source-triangles.bin","source-face-membership.bin",
        SUPPORT_VERTICES,"support-source-indices.bin","support-piece-membership.bin","COMPONENT-PIECES.json")}
    require(struct.unpack_from("<8sII",raw[SOURCE_VERTICES])==(b"MSH019V1",COUNTS[0][0],COUNTS[1][0]),"Changed canonical dimensions")
    require(struct.unpack_from("<8sII",raw[SUPPORT_VERTICES])==(b"MSH019S1",*SUPPORT_COUNTS),"Changed support dimensions")
    vertices=list(struct.iter_unpack("<3d",raw[SOURCE_VERTICES][16:]))
    faces=list(struct.iter_unpack("<3I",raw["source-triangles.bin"]))
    support=list(struct.iter_unpack("<3d",raw[SUPPORT_VERTICES][16:]))
    ids=[n for n, in struct.iter_unpack("<I",raw["support-source-indices.bin"])]
    membership=raw["support-piece-membership.bin"]
    face_members=raw["source-face-membership.bin"]
    require(len(vertices)==sum(row[0] for row in COUNTS) and len(faces)==sum(row[1] for row in COUNTS),"Incomplete canonical domains")
    require(len(support)==len(ids)==len(membership)==sum(SUPPORT_COUNTS) and len(face_members)==len(faces),"Incomplete support mapping")
    n=COUNTS[0][0]; f=COUNTS[0][1]; ns=SUPPORT_COUNTS[0]
    require(all(i<n for i in ids[:ns]) and all(n<=i<len(vertices) for i in ids[ns:]),"Support crossed canonical domain")
    require(all(max(face)<n for face in faces[:f]) and all(n<=min(face)<=max(face)<len(vertices) for face in faces[f:]),"Triangle crossed canonical domain")
    require(all(0<=piece<PIECE_COUNT for piece in membership+face_members),"Invalid piece identity")
    groups=[[] for _ in range(PIECE_COUNT)]
    point_ids=[set() for _ in groups]
    face_groups=[[] for _ in groups]
    for index,piece,point in zip(ids,membership,support,strict=True):
        require(struct.pack("<3d",*point)==struct.pack("<3d",*vertices[index]) and index not in point_ids[piece],"Changed or repeated canonical point")
        groups[piece].append(point); point_ids[piece].add(index)
    for face,piece in zip(faces,face_members,strict=True):
        require(set(face)<=point_ids[piece],"Original triangle escapes its local support")
        face_groups[piece].append([vertices[i] for i in face])
    require(all(groups) and set().union(*point_ids)==set(range(len(vertices))),"Incomplete source coverage")
    labels=json.loads(raw["COMPONENT-PIECES.json"])["pieces"]
    return source, vertices, faces, groups, face_groups, point_ids, labels


def verify():
    source, vertices, faces, groups, face_groups, _, _ = read_source()
    channels = []
    for name, x, y in (("upper loop", 0.0, 4.1), ("negative lower loop", -3.0, -3.7),
                       ("positive lower loop", 3.0, -3.7)):
        channel = [(x - 0.12, y, -7), (x + 0.12, y, -7), (x, y + 0.18, -7)]
        witness = clearance_witness(groups, face_groups, channel, 8, 0.40, name)
        channels.append({"name": name, **witness})
    return station_witness(
        ROOT, hull="SH019", source_sha=source["encoded"][SOURCE_VERTICES]["sha256"],
        vertices=vertices, face_count=len(faces), groups=groups, rail_vertex=2862,
        aligned_minimum=40, off_minimum=1.5, full_off_minimum=0.69,
        channels={"serviceLoopChannels": channels},
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    result = verify()
    if args.write:
        DESTINATION.parent.mkdir(parents=True, exist_ok=True)
        DESTINATION.write_bytes(json_bytes(result))
    else:
        require(same_witness(json.loads(DESTINATION.read_bytes()), result), "SH019 independent fit witness changed")
    print("SH019 source fit, opening, lip contact and launch independently verified")


if __name__ == "__main__":
    main()
