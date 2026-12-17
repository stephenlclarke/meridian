"""Exact source proofs for Buffalo corridors, bridge attachment and SH028 contact."""
from fractions import Fraction
import hashlib
from itertools import product
import json
from math import isqrt
import struct
import tomllib

from buffalo_source_geometry import ROOT
from hull_contact_geometry import GUARD_MM, bounds, dot, require, station_clearance
from hull_contact_geometry import points as vertices


SH028 = 'assets/legacy/sh028.physics'


def planes_mm(pieces, obstacle, axes):
    results = []
    for piece, axis in zip(pieces, axes, strict=True):
        require(dot(axis, axis) > 0 and all(type(v) is int for v in axis), 'invalid separating axis')
        gap = min(dot(axis, p) for p in obstacle) - max(dot(axis, p) for p in piece)
        require(gap > 0, 'corridor has no separating plane')
        results.append(isqrt((gap * 1000)**2 // dot(axis, axis)) - GUARD_MM)
    return min(results)


def lip_intersection(triangle, vertex, x, z):
    a, b, c = triangle
    require(a[2] == b[2] == c[2], 'wrong station lip plane')
    t = (a[2] + vertex[2] - Fraction(z[0])) / (Fraction(z[1]) - Fraction(z[0]))
    x, y = Fraction(x) - vertex[0], vertex[1]
    denom = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    require(0 < t < 1 and denom != 0, 'no strict lip plane crossing')
    u = ((x - a[0]) * (c[1] - a[1]) - (y - a[1]) * (c[0] - a[0])) / denom
    v = ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) / denom
    require(min(u, v, 1-u-v)>0, 'lip crossing misses strict source face interior')
    return {'fraction':float(t),'pointMetres':list(map(float,(x,y,a[2]))),
            'barycentrics':list(map(float,(1-u-v,u,v)))}


def opaque_plinth(data, positions, spec, joint_y, joint_z):
    detail, native = data['design'], data['nativeDesign']
    plinth = positions[slice(*spec['detailedVertices'])]
    require(plinth == positions[slice(*spec['nativeVerticesGlobal'])], 'plinth differs between sources')
    deck = positions[slice(*spec['deckVertices'])]
    p_low, p_high = bounds(plinth)
    d_low, d_high = bounds(deck)
    require(set(deck) == set(product(*zip(d_low, d_high, strict=True))), 'wrong deck corners')
    rings = []
    for y in (p_low[1], p_high[1]):
        ring = [(x, z) for x, h, z in plinth if h == y]
        lo, hi = bounds(ring)
        require(set(ring) == set(product(*zip(lo, hi, strict=True))), 'wrong plinth end rectangle')
        rings.append((lo, hi))

    def plinth_inside(point):
        x, y, z = point
        t = (y - p_low[1]) / (p_high[1] - p_low[1])
        slices = [
            tuple(a + (b - a) * t for a, b in zip(bottom, top, strict=True))
            for bottom, top in zip(*rings, strict=True)
        ]
        return 0 < t < 1 and all(a < q < b for a, q, b in zip(slices[0], (x,z), slices[1], strict=True))

    # Every corner of this 0.5 m cube belongs to both convex stock supports.
    joint = product((Fraction(-1, 4), Fraction(1, 4)), joint_y, joint_z)
    for point in joint:
        require(plinth_inside(point) and all(a < p < b for a,p,b in zip(d_low,point,d_high,strict=True)),
                'plinth lost the interior deck intersection')
    d_face, n_face = spec['detailedCabinFace'], spec['nativeCabinFace']
    require(detail['faceMaterials'][d_face]==2 and native['faceMaterials'][n_face]==2,
            'lower cabin witness is not opaque')
    require(detail['materials'][2]['colour'] & 255 == 255 and native['materials'][2]['colour'] & 255 == 255,
            'opaque cabin material lost alpha')
    placement = tuple(sum(positions[i][axis] for i in detail['faces'][d_face])/3 for axis in range(3))
    require(spec['nativeVertex'] in native['faces'][n_face], 'native anchor missed the known opaque triangle')
    n_anchor=positions[2056+spec['nativeVertex']]
    for point in (placement,n_anchor):
        require(plinth_inside(point), 'lower cabin missed strict tapered plinth volume')
    return {'heightMetres':float(p_high[1]-p_low[1]),
            'certifiedInteriorDeckJointCubeSideMetres':0.5,
            'detailedOpaqueCabinPointMetres':list(map(float,placement)),
            'nativeOpaqueCabinPointMetres':list(map(float,n_anchor))}


def verify(fixture, folder, *, joint_y, joint_z, corridor_minimum, aligned_minimum):
    data = json.loads((ROOT / fixture).read_bytes())
    source_vertices = f'{folder}/source.vertices'
    membership = f'{folder}/source-piece-membership.bin'
    resource = f'{folder}/resource.toml'
    padding = data['paddingMetres']
    require(
        isinstance(padding, float) and Fraction(str(padding)) == Fraction(21, 1000),
        'wrong certificate guard',
    )
    frozen={}
    for key in (source_vertices,membership,resource,SH028):
        raw=(ROOT/key).read_bytes()
        require(hashlib.sha256(raw).hexdigest()==data['sourcePins'][key], 'wrong source: '+key)
        frozen[key]=raw
    points=vertices(frozen[source_vertices][16:])
    require(len(points)==len(frozen[membership])==2336, 'wrong source point count')
    pieces=[[] for _ in range(57)]
    for slot,point in zip(frozen[membership],points,strict=True):
        pieces[slot].append(point)
    mm=[]
    for row in data['corridors']:
        a=[tuple(map(Fraction,p)) for p in row['triangle']]
        d=Fraction(row['translationZ'])
        mm.append(planes_mm(pieces,a+[(x,y,z-d) for x,y,z in a],row['axes']))
    require(len(mm)==2 and min(mm) >= corridor_minimum, 'an interdrum corridor lost its certified clearance')
    require(list(map(float,points[data['rim']['sourceVertex']]))==data['rim']['metres'],
            'source drum contact changed')

    a=frozen[SH028]
    magic,vc,fc=struct.unpack_from('<8sII',a)
    require(magic==b'MPHYS001' and fc==488, 'wrong SH028 station')
    finish=16+24*vc
    source=vertices(a[16:finish])
    faces=[[source[i] for i in face] for face in struct.iter_unpack('<3I',a[finish:])]
    boxes=list(map(bounds,faces))
    dock=data['station']
    start=station_clearance(pieces,boxes,dock['actorX'],[dock['lipCentreZ'][0]]*2)
    aligned=station_clearance(pieces,boxes,0,dock['alignedZ'])
    require(start>=978 and aligned >= aligned_minimum, 'SH028 clear controls no longer certified')
    lip=lip_intersection(faces[dock['face']],points[dock['nativeGlobalVertex']],
                         dock['actorX'],dock['lipCentreZ'])
    plinth=opaque_plinth(tomllib.loads(frozen[resource].decode()),points, data['plinth'], joint_y, joint_z)
    return {'corridorClearanceMillimetres':mm,'lipStartClearanceMillimetres':start,
            'alignedClearanceMillimetres':aligned,'sourceLipWitness':lip,'plinth':plinth}
