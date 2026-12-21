"""Reproduce the two original Tapir inspection and overlap receipts."""

from collections import defaultdict
from fractions import Fraction
import hashlib
import json
import tomllib

import numpy as np
from scipy.spatial import ConvexHull, QhullError
import trimesh

from hull_section_rebuild import rebuilt_section
from import_goshawk_envelope_source import components

from measure_banteng_geometry import section, solid
from verify_eagle_cruiser_geometry import inside_y

BUDGET = 512
# Qhull and BLAS differ by a few ulps on the pinned macOS and Ubuntu wheels.
# This bound applies to score ranking. Contact tests still use their specified clearance.
SCORE_ROUNDOFF = 1e-12
SHUTTLE_CASING = "engine_pair/positive side/propulsion casing"


def model_parts(model, label):
    parted = []
    for vertices in components(model):
        remap = {index: i for i, index in enumerate(vertices)}
        faces = [(i, [remap[v] for v in row]) for i, row in enumerate(model["faces"]) if row[0] in remap]
        mesh = trimesh.Trimesh([model["vertices"][v] for v in vertices], [f for _, f in faces], process=False)
        if parted:
            solid(mesh)
        elif mesh.euler_number != 0 or not mesh.is_watertight or not mesh.is_winding_consistent or mesh.volume <= 0:
            raise ValueError(f"{label} loop is not a closed torus")
        parted.append((mesh, [i for i, _ in faces]))
    return parted


def hull_of(points, indices):
    result = ConvexHull(points[indices])
    assert len(result.vertices) == len(indices)
    return result


def plane_distance(points, hull):
    return np.max(points @ hull.equations[:, :3].T + hull.equations[:, 3], axis=1)


def start_indices(points, options):
    indices = [min(options, key=lambda i: points[i, 2]),
               max(options, key=lambda i: points[i, 2])]
    a, b = points[indices]
    indices.append(max(options, key=lambda i: np.linalg.norm(np.cross(points[i]-a,b-a))))
    c = points[indices[-1]]
    normal = np.cross(b-a,c-a)
    indices.append(max(options, key=lambda i: abs((points[i]-a) @ normal)))
    return sorted(set(indices))


def removal_score(points, witnesses, indices):
    z = points[:, 2]
    subset = z[indices]
    if subset.min() != z.min() or subset.max() != z.max():
        return None
    try:
        hull = hull_of(points, indices)
    except QhullError:
        return None
    if len(witnesses) and max(plane_distance(witnesses, hull)) >= -.0001:
        return None
    return max(plane_distance(points, hull)), indices


def minimize(points, witnesses, ids):
    while len(ids) > 4:
        choices = []
        for remove in ids:
            score = removal_score(points, witnesses, [i for i in ids if i != remove])
            if score is not None:
                choices.append(score)
        if not choices:
            break
        best = min(score for score, _ in choices)
        ids = min(indices for score, indices in choices if score <= best + SCORE_ROUNDOFF)
    return ids


def score_winner(scores, recorded_tie=None):
    """Rank real scores in priority order and certify any recorded choice."""
    if not scores:
        raise ValueError("Tapir rebuild has no eligible candidate")
    candidates = list(scores)
    for criterion in range(len(scores[candidates[0]])):
        best = min(scores[index][criterion] for index in candidates)
        candidates = [index for index in candidates
                      if scores[index][criterion] <= best + SCORE_ROUNDOFF]
        if recorded_tie is not None and criterion == recorded_tie[0]:
            winner = recorded_tie[1]
            if len(candidates) < 2 or winner not in candidates:
                raise ValueError(f"Recorded Tapir choice {winner} is outside its score tie")
            return winner
    if recorded_tie is not None:
        raise ValueError("Recorded Tapir tie has an unknown score criterion")
    return min(candidates)


def choose_addition(points, indices, options, required, recorded_tie):
    scores = {}
    for index in (i for i in options if i not in indices):
        ids = sorted([*indices, index])
        hull = hull_of(points, ids)
        error = np.maximum(plane_distance(points,hull),0)
        missing = np.maximum(plane_distance(required,hull)+.0001,0) if len(required) else []
        scores[index] = (max(missing, default=0.), float(max(error)), float(np.mean(error**2)))
    return sorted([*indices, score_winner(scores, recorded_tie)])


COLLARS = (0,)
MAJOR = tuple(range(24))
MINOR = tuple(range(0, 8, 2))


def collar_section(row):
    vertices, faces, materials, mappings = row
    chosen = [vertices[major*8+minor] for major in MAJOR for minor in MINOR]
    points = np.array(chosen)
    faces = []
    width, height = len(MINOR), len(MAJOR)
    for major in range(height):
        after = (major+1) % height
        for minor in range(width):
            following = (minor+1) % width
            a, b = major*width+minor, after*width+minor
            c, d = after*width+following, major*width+following
            faces.extend([[a,b,c],[a,c,d]])
    mesh = trimesh.Trimesh(points, faces, process=False)
    if mesh.volume < 0:
        faces = [face[::-1] for face in faces]
        mesh = trimesh.Trimesh(points, faces, process=False)
    assert mesh.euler_number == 0 and mesh.is_watertight and mesh.is_winding_consistent and mesh.volume > 0
    mat = set(materials).pop()
    uv = {}
    for old_face, mapping in zip(row[1], mappings, strict=True):
        for original, uv_value in zip(old_face, mapping["uv"], strict=True):
            uv.setdefault(original, uv_value)
    ids = [major*8+minor for major in MAJOR for minor in MINOR]
    mapped = [{"texture": mappings[0]["texture"], "uv": [uv[ids[i]] for i in face]} for face in faces]
    return chosen, faces, [mat]*len(faces), mapped


def exact_faces(mesh):
    return [[tuple(map(Fraction, vertex)) for vertex in face] for face in mesh.triangles.tolist()]


def common_contact(meshes, original_witness):
    if all(mesh.contains([original_witness])[0] for mesh in meshes):
        candidates = [original_witness]
    else:
        lo = np.maximum.reduce([m.bounds[0] for m in meshes])
        hi = np.minimum.reduce([m.bounds[1] for m in meshes])
        assert np.all(lo < hi)
        rng = np.random.default_rng(98)
        samples = rng.uniform(lo,hi,(24576,3)).round(7)
        for mesh in meshes:
            if len(samples):
                samples = samples[mesh.contains(samples)]
        candidates = samples.tolist()
    surfaces = [exact_faces(mesh) for mesh in meshes]
    for point in candidates:
        try:
            parity = [inside_y(tuple(map(Fraction,point)), faces) for faces in surfaces]
        except ValueError:
            continue
        if all(n % 2 for row in parity for n in row):
            return point
    return None


def constrain_collars(native, collars, archive, scale, label):
    vertices_metres = [[axis * scale for axis in point] for point in native["vertices"]]
    original = model_parts(dict(native, vertices=vertices_metres), label)
    constraints = []
    for row in archive:
        a,b = row["parts"]
        point = row["pointMetres"]
        torus = next((i for i in (a,b) if i in collars), None)
        meshes = [original[a][0], original[b][0]]
        if torus is not None:
            vertices, triangles = collars[torus][:2]
            reduced = trimesh.Trimesh(np.array(vertices)*scale, triangles, process=False)
            shared = common_contact([*meshes,reduced], point)
            if shared is None:
                raise ValueError(f"Collar angular sampling loses contact {(a,b)}")
            point = shared
        parity = [inside_y(tuple(map(Fraction,point)), exact_faces(mesh)) for mesh in meshes]
        constraints.append({"parts":row["parts"], "pointMetres":point, "hitCountsAboveBelow":parity})
    return constraints


def choose_section_to_grow(states, recorded_tie):
    scores = {}
    for index, (points, _, options, ids) in states.items():
        if len(options) > len(ids):
            scores[index] = (-max(plane_distance(points, hull_of(points, ids))),)
    return score_winner(scores, recorded_tie)


def shape_budget(sections, parts, overlaps, collars, scale, additions, growth):
    required = defaultdict(list)
    for row in overlaps:
        for index in row["parts"]:
            required[index].append(row["pointMetres"])
    states = {}
    for index, (part, row) in enumerate(zip(parts,sections,strict=True)):
        if part["creatorMethod"] == "Mesh.strut / Hull.box" or part["creatorMethod"] == "Mesh.well" or index in collars:
            continue
        points = np.array(row[0])*scale
        witnesses = np.asarray(required[index]).reshape(-1,3)
        options = sorted(map(int,ConvexHull(points).vertices))
        ids = start_indices(points,options)
        while len(witnesses) and max(plane_distance(witnesses,hull_of(points,ids))) >= -.0001:
            tie = additions.pop((index, tuple(ids)), None)
            ids = choose_addition(points, ids, options, witnesses, tie)
        states[index] = [points, witnesses, options, minimize(points,witnesses,ids)]
    fixed = sum(part["faceCount"] for part in parts if part["index"] not in states and part["index"] not in collars)
    fixed += sum(len(row[1]) for row in collars.values())
    def faces():
        return fixed + sum(2*len(ids)-4 for *_,ids in states.values())
    print("minimum",faces(), {i:len(state[-1]) for i,state in states.items()},flush=True)
    assert faces() <= BUDGET, ("constraints require", faces())
    while faces() < BUDGET:
        index = choose_section_to_grow(states, growth.pop(faces(), None))
        points, witnesses, options, ids = states[index]
        tie = additions.pop((index, tuple(ids)), None)
        states[index][3] = choose_addition(points, ids, options, witnesses, tie)
    if additions or growth:
        raise ValueError("Tapir rebuild did not reach all recorded score ties")
    print("faces", faces(), "selected sizes", {i:len(row[3]) for i,row in states.items()},flush=True)
    return {i:row[3] for i,row in states.items()}


def rebuild_shuttle_casing(row, ids):
    vertices, faces, materials, mappings = row
    points = np.asarray(vertices)
    # Centre the near-coplanar cap for Qhull and surface lookup. Keep the
    # authored vertex coordinates when serialising the rebuilt casing.
    origin = (points.min(axis=0) + points.max(axis=0)) / 2
    centred = ((points - origin).tolist(), faces, materials, mappings)
    _, patch, materials, mappings = rebuilt_section(centred, ids)
    return [vertices[index] for index in ids], patch, materials, mappings


def build_candidate(original, parts, sections, collars, selected, scale, hull_id):
    keys = ("vertices", "faces", "faceMaterials", "faceTextures")
    output = original | {key:[] for key in keys}
    bindings = []
    detached = []
    exact_parts = []
    for index, (part, row) in enumerate(zip(parts,sections,strict=True)):
        ids = selected.get(index)
        if index in collars:
            derived = collars[index]
        elif ids is not None:
            rebuild = (rebuild_shuttle_casing if hull_id == "SH105" and part["name"] == SHUTTLE_CASING
                       else rebuilt_section)
            derived = rebuild(row, ids)
        else:
            derived = row
        vertices, faces, materials, mappings = derived
        exact_parts.append([[tuple(Fraction(c*scale) for c in vertices[i]) for i in face] for face in faces])
        if set(materials) != set(row[2]):
            detached.append(index)
        start = len(output["vertices"])
        bindings.append({key:part[key] for key in ("index","name","creatorMethod")} | {
            "vertexStart": start, "vertexCount":len(vertices),
            "faceStart": len(output["faces"]), "faceCount":len(faces),
        })
        output["vertices"].extend(vertices)
        output["faces"].extend([[i+start for i in face] for face in faces])
        output["faceMaterials"].extend(materials)
        output["faceTextures"].extend(mappings)
    return output, bindings, detached, exact_parts


def retained_witnesses(archive, exact_parts):
    witnesses = []
    for row in archive:
        point = tuple(map(Fraction,row["pointMetres"]))
        hits = [inside_y(point,exact_parts[i]) for i in row["parts"]]
        assert all(all(n % 2 for n in result) for result in hits), row["parts"]
        witnesses.append(row | {"candidateHitCountsAboveBelow":hits})
    return witnesses


def unique_replay_fields(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("Tapir replay metadata contains a duplicate field")
    return fields


def load_replay_ties(integration):
    path = integration / "REPLAY-TIES.json"
    data = path.read_bytes()
    criteria = json.loads((integration / "CRITERIA.json").read_bytes(),
                          object_pairs_hook=unique_replay_fields)
    pin = criteria["replayPins"].get(f"integration/{integration.name}/{path.name}")
    if hashlib.sha256(data).hexdigest() != pin:
        raise ValueError("Tapir score ties do not match the pinned source")
    ties = json.loads(data, object_pairs_hook=unique_replay_fields)
    additions = {(part, tuple(active)): (criterion, winner)
                 for part, active, criterion, winner in ties["vertexAdditions"]}
    growth = {faces: (0, winner) for faces, winner in ties["sectionGrowth"]}
    if len(additions) != len(ties["vertexAdditions"]) or len(growth) != len(ties["sectionGrowth"]):
        raise ValueError("Tapir score ties contain a duplicate decision")
    return additions, growth


def replay_candidate(*, label, hull_id, scale, source_sha256, owner_sha256, original_path, integration):
    resource = (original_path / "resource.toml").read_bytes()
    owner = (integration / "ORIGINAL-OWNERSHIP.json").read_bytes()
    assert hashlib.sha256(resource).hexdigest() == source_sha256
    assert hashlib.sha256(owner).hexdigest() == owner_sha256
    original = tomllib.loads(resource.decode())["nativeDesign"]
    ownership = json.loads(owner)
    parts = ownership["models"]["nativeDesign"]["parts"]
    archive = json.loads((integration / "ARCHIVED-OVERLAPS.json").read_bytes())["interiorOverlaps"]
    assert len(parts) == 14 and len(archive) == 7
    sections = [section(original,part) for part in parts]
    collars = {index:collar_section(sections[index]) for index in COLLARS}
    archive = constrain_collars(original, collars, archive, scale, label)
    additions, growth = load_replay_ties(integration)
    selected = shape_budget(sections, parts, archive, collars, scale, additions, growth)
    output, bindings, detached, exact_parts = build_candidate(original, parts, sections, collars, selected, scale, hull_id)
    witnesses = retained_witnesses(archive, exact_parts)
    assert len(output["faces"]) == BUDGET
    print("retained",len(witnesses),"material subsets",detached,flush=True)
    result = {
        "id":hull_id, "role":"derived native inspection candidate",
        "originalSourceSHA256":ownership["geometrySHA256"], "r3SHA256":ownership["contractSHA256"],
        "selectedSourceVertexIndices":selected, "collars":{"majorIndices":MAJOR,"minorIndices":MINOR}, "wellMaterialSubsets":detached,
        "nativeCandidate":output, "parts":bindings,
    }
    if ((json.dumps(result, separators=(",", ":")) + "\n").encode()
            != (original_path / "GENERATED-COLLISION.json").read_bytes()):
        raise ValueError(f"{label} candidate replay differs")
    if ((json.dumps(witnesses, indent=2) + "\n").encode()
            != (integration / "RETAINED-OVERLAPS.json").read_bytes()):
        raise ValueError(f"{label} overlap replay differs")
