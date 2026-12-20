"""Execute one reviewed, compiled Rust whole-five harness and seal its output.

The compiler owner supplies the exact source manifest and compiled binary.
This host wrapper uses filesystem/monotonic time; the geometry library does not.
"""
import argparse
from collections import Counter, defaultdict
from fractions import Fraction
import hashlib
from itertools import combinations
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def save(path, value):
    with path.open('x', encoding='utf-8') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')
        stream.flush()
        os.fsync(stream.fileno())


def verify_source(project, manifest):
    files = manifest['files']
    head = manifest.get('head', manifest.get('sourceCommit', manifest.get('commit')))
    tree = manifest.get('tree', manifest.get('sourceTree'))
    for value in (head, tree):
        if not isinstance(value, str) or len(value) != 40 or any(c not in '0123456789abcdef' for c in value):
            raise ValueError('Need exact source commit and tree')
    required = ['Cargo.toml', 'Cargo.lock',
                'crates/meridian-geometry/Cargo.toml',
                'crates/meridian-geometry/src/bin/original_five.rs',
                'crates/meridian-geometry/tools/run_original_five.py']
    required += ['crates/meridian-geometry/src/' + name + '.rs' for name in
                 ('lib', 'adapter', 'arrangement', 'budget', 'certificate', 'exact', 'source')]
    source_dir = project / 'crates/meridian-geometry/src'
    required += sorted(path.relative_to(project).as_posix() for path in source_dir.rglob('*.rs'))
    required += ['crates/meridian-geometry/fixtures/' + ident + '.facets' for ident in
                 ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')]
    required += ['crates/meridian-geometry/fixtures/ORIGINAL-BINDINGS.json',
                 'crates/meridian-geometry/integration/WHOLE-FIVE-CRITERIA.json']
    if any(name not in files for name in required):
        raise ValueError('Source binding misses harness/library/input or workspace files')
    verify_source_paths(project, files)
    helper = project / 'crates/meridian-geometry/tools/run_original_five.py'
    if helper.resolve() != Path(__file__).resolve():
        raise ValueError('Execute the helper from the verified frozen source')
    return head, tree


def verify_source_paths(project, files):
    for name, pin in files.items():
        relative = Path(name)
        if relative.is_absolute() or '..' in relative.parts:
            raise ValueError('Unsafe source binding path')
        path = project / relative
        if path.is_symlink() or not path.resolve(strict=True).is_relative_to(project):
            raise ValueError('Source path escapes frozen workspace')
        expected = pin['sha256'] if isinstance(pin, dict) else pin
        if digest(path) != expected:
            raise ValueError('Source binding mismatch: ' + name)

def verify_original_exports(project):
    fixtures = project / 'crates/meridian-geometry/fixtures'
    rows = json.loads((fixtures / 'ORIGINAL-BINDINGS.json').read_bytes())
    ids = ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')
    if [row['id'] for row in rows] != list(ids):
        raise ValueError('Original bindings changed the five declared inputs')
    exports = {row['id']: row['exportSHA256'] for row in rows}
    for ident, expected in exports.items():
        if digest(fixtures / f'{ident}.facets') != expected:
            raise ValueError('Original export differs from its pinned SHA-256: ' + ident)
    return exports


def check_guard_refusal(row, charged):
    kind = row['failure']['kind']
    if kind not in ('Operations', 'Storage'):
        return
    rejection = row.get('budgetRejection')
    if not isinstance(rejection, dict) or rejection.get('kind') != kind:
        raise ValueError('Rust terminal guard refusal lacks its rejection snapshot')
    if rejection.get('source') != row['failure']['source']:
        raise ValueError('Rust terminal guard snapshot names a different source')
    _, storage_base, before, after, attempt, retained, scratch, ops, storage = verified_rejection_fields(row, rejection, charged)
    if kind == 'Operations':
        if not before <= ops < after == before + attempt or scratch != 0:
            raise ValueError('Rust terminal operation refusal did not cross its work limit')
    else:
        required = rejection['requiredMemberships']
        if (type(required) is not int or required != retained + scratch or required <= storage
                or before != after or attempt != 0 or before > ops
                or row['peakStorageMemberships'] < storage_base + required):
            raise ValueError('Rust terminal storage refusal did not cross its storage limit')


def verified_rejection_fields(row, rejection, charged):
    limits = rejection['activeLimits']
    values = [rejection[key] for key in (
        'operationBase', 'storageBase', 'operationsBefore', 'operationsAfter',
        'attemptedOperations', 'retainedBeforeCleanup', 'attemptedScratch')]
    values += [limits['operations'], limits['storageMemberships']]
    if any(type(value) is not int or value < 0 for value in values):
        raise ValueError('Rust terminal guard measurements must be non-negative integers')
    operation_base, storage_base, _, after, _, retained, _, ops, storage = values
    if operation_base + ops != 2000000 or storage_base + storage != 100000:
        raise ValueError('Rust terminal snapshot changed the remaining allowance')
    if operation_base + after != charged:
        raise ValueError('Rust terminal snapshot operations differ from its case total')
    if retained > storage or storage_base + retained > row['peakAdmittedReservationMemberships']:
        raise ValueError('Rust terminal guard snapshot exceeds admitted storage')
    return values


def validate_terminal(terminal, code, exports):
    names = ('bound_original_decode', 'original_construction', 'source_and_affine_fields',
             'complete_facet_certificates', 'closed_topology_and_limits')
    ids = ('SH010', 'SH011', 'SH016', 'SH017', 'SH166')
    if terminal['declaredBodies'] != 25 or [row['id'] for row in terminal['cases']] != list(ids):
        raise ValueError('Rust terminal changed declared cases or body count')
    counts = {'PASS': 0, 'REFUSED': 0, 'FAIL': 0, 'UNRUN': 0}
    for row in terminal['cases']:
        validate_terminal_case(row, names, exports, counts)
    for status, key in [('PASS', 'bodiesPass'), ('REFUSED', 'bodiesRefused'),
                        ('FAIL', 'bodiesFail'), ('UNRUN', 'bodiesUnrun')]:
        if terminal[key] != counts[status]:
            raise ValueError('Rust terminal aggregate count mismatch')
    complete = counts['PASS'] == 25
    expected_status = 'COMPLETE_RUST_CANDIDATES_CHECKED' if complete else 'ORIGINAL_GEOMETRY_BLOCKERS_RETAINED'
    if terminal.get('status') != expected_status:
        raise ValueError('Rust terminal status disagrees with case outcomes')
    if (code == 0) != complete or code not in (0, 1):
        raise ValueError('Rust process status disagrees with case outcomes')
    if terminal['all171Accepted'] or terminal['nativeAcceptance']:
        raise ValueError('Rust terminal grants broader acceptance')


def validate_terminal_case(row, names, exports, counts):
    expected_limits = {'operations': 2000000, 'storageMemberships': 100000, 'rationalBits': 4096, 'triangles': 512}
    if row.get('limits') != expected_limits:
        raise ValueError('Rust terminal changed a frozen case limit')
    if [body['name'] for body in row['bodies']] != list(names):
        raise ValueError('Rust terminal changed per-case criteria')
    statuses = [body['status'] for body in row['bodies']]
    charged, body_peak = validate_terminal_bodies(row, exports, counts)
    if type(row['operations']) is not int or row['operations'] != charged:
        raise ValueError('Rust terminal case operations differ from its body measurements')
    failure = validate_terminal_failure(row, statuses, charged)
    validate_case_summary(row, statuses, failure, body_peak)


def validate_terminal_bodies(row, exports, counts):
    charged = 0
    body_peak = 0
    for body in row['bodies']:
        if body['status'] not in counts or body['sourceAsset'] != row['id']:
            raise ValueError('Rust terminal body identity or status mismatch')
        if body['sourceInputSHA256'] != exports[row['id']]:
            raise ValueError('Rust terminal body changed bound original input')
        counts[body['status']] += 1
        measurement = terminal_body_measurement(body)
        if measurement is None:
            continue
        delta, peak = measurement
        charged += delta
        body_peak = max(body_peak, peak)
        if body['status'] == 'PASS' and (charged > 2000000 or peak > 100000):
            raise ValueError('Rust terminal body passed beyond its declared resource limits')
    return charged, body_peak


def terminal_body_measurement(body):
    delta, peak = body['chargedOperationDelta'], body['peakStorageAtBodyTerminal']
    if body['status'] == 'UNRUN':
        if delta is not None or peak is not None:
            raise ValueError('Rust terminal reports measurements for an unrun body')
        return None
    if type(delta) is not int or type(peak) is not int or min(delta, peak) < 0:
        raise ValueError('Rust terminal body measurements must be non-negative integers')
    return delta, peak


def validate_terminal_failure(row, statuses, charged):
    for index, status in enumerate(statuses):
        if status != 'PASS' and any(value != 'UNRUN' for value in statuses[index+1:]):
            raise ValueError('Rust terminal ran checks after a failed dependency')
    failures = [status for status in statuses if status in ('FAIL', 'REFUSED')]
    failure = row.get('failure')
    if failures:
        if len(failures) != 1 or not isinstance(failure, dict):
            raise ValueError('Rust terminal failed body lacks one typed failure')
        validate_typed_refusal(row, failures[0], failure, charged)
    elif failure is not None or any(status != 'PASS' for status in statuses):
        raise ValueError('Rust terminal incomplete case lacks a typed failure')
    return failure


def validate_typed_refusal(row, status, failure, charged):
    guard_kinds = ('Operations', 'Storage', 'Rational', 'TriangleLimit')
    semantic_kinds = ('InvalidInput', 'Degenerate', 'ConflictingFields', 'NonManifold',
                      'UncertifiedContact', 'InvalidWitness')
    kind = failure.get('kind')
    if kind not in guard_kinds + semantic_kinds:
        raise ValueError('Rust terminal failure kind is missing or unknown')
    expected_status = 'REFUSED' if kind in guard_kinds else 'FAIL'
    if status != expected_status:
        raise ValueError('Rust terminal typed failure disagrees with body status')
    if type(failure.get('operationsAtRefusal')) is not int or failure['operationsAtRefusal'] != charged:
        raise ValueError('Rust terminal failure operations disagree with its case total')
    if charged > 2000000 and kind != 'Operations':
        raise ValueError('Rust terminal exceeded operations without operation refusal')
    check_guard_refusal(row, charged)


def validate_case_summary(row, statuses, failure, body_peak):
    if row['completeCandidateReturned'] != (statuses[1] == 'PASS'):
        raise ValueError('Rust terminal candidate disagrees with construction')
    if row['allCandidateChecksPassed'] != all(value == 'PASS' for value in statuses):
        raise ValueError('Rust terminal candidate-check summary mismatch')
    attempted = row['peakStorageMemberships']
    admitted = row['peakAdmittedReservationMemberships']
    retained = row['retainedBudgetMembershipsAtTerminal']
    if any(type(value) is not int for value in (attempted, admitted, retained)):
        raise ValueError('Rust terminal storage counters must be exact integers')
    if not 0 <= retained <= admitted <= min(attempted, 100000):
        raise ValueError('Rust terminal confuses admitted storage with a refused attempt')
    if attempted != body_peak:
        raise ValueError('Rust terminal case peak differs from its body measurements')
    if attempted > 100000 and (failure is None or failure['kind'] != 'Storage'):
        raise ValueError('Rust terminal exceeded storage without storage refusal')
    if row['fleetAdmission']:
        raise ValueError('Rust terminal grants fleet admission')


def exact_rational(value, *, coordinate=False):
    if not isinstance(value, str) or len(value) > 2500:
        raise ValueError('Rust result contains an invalid rational')
    fields = value.split('/')
    if len(fields) not in (1, 2) or not fields[0].removeprefix('-').isascii()             or not fields[0].removeprefix('-').isdigit():
        raise ValueError('Rust result contains an invalid rational numerator')
    if len(fields) == 2 and (not fields[1].isascii() or not fields[1].isdigit() or int(fields[1]) == 0):
        raise ValueError('Rust result contains an invalid rational denominator')
    number = Fraction(value)
    if coordinate and max(number.numerator.bit_length(), number.denominator.bit_length()) > 4096:
        raise ValueError('Rust result coordinate exceeds the rational bit limit')
    return number


def facet_record(line):
    parts = line.split(' ')
    if len(parts) != 18 or any(len(value) > 2500 or value.count('/') != 1 for value in parts[3:]):
        raise ValueError('Rust result contains an incomplete facet record')
    source = tuple(int(value) for value in parts[:2])
    style = bytes.fromhex(parts[2])
    values = [exact_rational(value, coordinate=True) for value in parts[3:]]
    return source, style, [tuple(values[index:index+5]) for index in (0, 5, 10)]


def cross2(a, b, c):
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def source_projection(original):
    areas = [cross2(*[tuple(vertex[i] for i in range(3) if i != axis)
                      for vertex in original]) for axis in range(3)]
    return max(range(3), key=lambda index: abs(areas[index]))


def project_facet_point(vertex, axis):
    return tuple(vertex[i] for i in range(3) if i != axis)


def projected_triangle(original, triangle):
    axis = source_projection(original)
    a, b, c = (project_facet_point(vertex, axis) for vertex in original)
    denominator = cross2(a, b, c)
    result = [project_facet_point(vertex, axis) for vertex in triangle]
    if denominator == 0 or cross2(*result) * denominator <= 0:
        raise ValueError('Rust result candidate winding disagrees with its source')
    for vertex, point in zip(triangle, result, strict=True):
        weights = [cross2(point, b, c) / denominator, cross2(a, point, c) / denominator,
                   cross2(a, b, point) / denominator]
        if any(weight < 0 for weight in weights):
            raise ValueError('Rust result candidate vertex lies outside its original facet')
        if any(sum(weight * corner[index] for weight, corner in
                   zip(weights, original, strict=True)) != vertex[index]
               for index in (axis, 3, 4)):
            raise ValueError('Rust result candidate changed its source plane or UV field')
    return tuple(sorted(result))


def evidence_points(rows, *, size=None, minimum=0):
    if not isinstance(rows, list) or len(rows) < minimum or (size is not None and len(rows) != size):
        raise ValueError('Rust result contains an invalid witness point sequence')
    points = []
    for point in rows:
        if not isinstance(point, list) or len(point) != 2:
            raise ValueError('Rust result contains an invalid witness point')
        points.append(tuple(exact_rational(value, coordinate=True) for value in point))
    return points


def twice_area(points):
    return sum(a[0] * b[1] - a[1] * b[0] for a, b in zip(points, points[1:] + points[:1], strict=True))


def intersection_twice_area(subject, clip):
    for a, b in zip(clip, clip[1:] + clip[:1], strict=True):
        if not subject:
            return 0
        output = []
        for start, end in zip(subject, subject[1:] + subject[:1], strict=True):
            lower, upper = cross2(a, b, start), cross2(a, b, end)
            if (lower >= 0) != (upper >= 0):
                ratio = lower / (lower - upper)
                output.append(tuple(x + ratio * (y - x)
                                    for x, y in zip(start, end, strict=True)))
            if upper >= 0:
                output.append(end)
        subject = output
    return twice_area(subject)


def require_nonoverlapping(polygons):
    for index, polygon in enumerate(polygons):
        for other in polygons[:index]:
            if intersection_twice_area(polygon, other) > 0:
                raise ValueError('Rust result witness contains overlapping polygons')


def verify_link(sectors, boundary, allow_components=False):
    links = defaultdict(list)
    for point, neighbour in sectors:
        links[point].append(neighbour)
        links[neighbour].append(point)
    if not links or any(len(neighbours) > 2 for neighbours in links.values()):
        raise ValueError('Rust result contains an invalid contact link')
    undiscovered = set(links)
    components = 0
    while undiscovered:
        components += 1
        ends = 0
        pending = [next(iter(undiscovered))]
        while pending:
            point = pending.pop()
            if point not in undiscovered:
                continue
            undiscovered.remove(point)
            ends += len(links[point]) == 1
            pending.extend(links[point])
        if ends != (2 if boundary else 0):
            raise ValueError('Rust result contact link has a wrong boundary type')
    if components != 1 and not allow_components:
        raise ValueError('Rust result contains a disconnected contact link')


def triangle_incidence(triangles):
    incidence = defaultdict(list)
    sectors = defaultdict(list)
    for a, b, c in triangles:
        for point, following, preceding in ((a, b, c), (b, c, a), (c, a, b)):
            sectors[point].append((preceding, following))
            incidence[tuple(sorted((point, following)))].append(point < following)
    return incidence, sectors


def verify_contact_stars(rows, incidence, sectors, protected):
    boundary = set()
    for edge, orientations in incidence.items():
        if len(orientations) == 1:
            boundary.update(edge)
        elif sorted(orientations) != [False, True]:
            raise ValueError('Rust result witness contains inconsistent edge incidence')
    stars = {}
    for star in rows:
        (point,) = evidence_points([star['point']], size=1)
        if point in stars or type(star['boundaryPath']) is not bool:
            raise ValueError('Rust result contains an invalid witness contact star')
        stars[point] = (star['boundaryPath'], [
            tuple(evidence_points(sector, size=2)) for sector in star['sectors']])
    if stars != {point: (point in boundary, neighbours) for point, neighbours in sectors.items()}:
        raise ValueError('Rust result witness contact stars disagree with output incidence')
    for point, neighbours in sectors.items():
        verify_link(neighbours, point in boundary, point in protected)


def clip_segment(segment, cell):
    first, last = segment
    low, high = Fraction(0), Fraction(1)
    for a, b in zip(cell, cell[1:] + cell[:1], strict=True):
        start, end = cross2(a, b, first), cross2(a, b, last)
        if start < 0 and end < 0:
            return None
        if start < 0:
            low = max(low, start / (start - end))
        elif end < 0:
            high = min(high, start / (start - end))
    if low > high:
        return None
    return tuple(tuple(p + amount * (q - p) for p, q in zip(first, last, strict=True))
                 for amount in (low, high))


def verify_physical_segment(segment, edges, vertices):
    first, last = segment
    if first == last:
        if first not in vertices:
            raise ValueError('Rust result witness lost an isolated physical point')
        return
    axis = int(first[0] == last[0])
    current, end = sorted((first[axis], last[axis]))
    ranges = sorted(sorted((a[axis], b[axis])) for a, b in edges
                    if cross2(first, last, a) == cross2(first, last, b) == 0)
    for low, high in ranges:
        if low > current:
            break
        current = max(current, high)
        if current >= end:
            return
    raise ValueError('Rust result witness lost physical segment coverage')


def subtract_points(a, b):
    return tuple(x - y for x, y in zip(a, b, strict=True))


def xyz_cross(a, b):
    return (a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0])


def xyz_dot(a, b):
    return sum(x * y for x, y in zip(a, b, strict=True))


def bounds_xyz(vertices):
    return [(min(p[axis] for p in vertices), max(p[axis] for p in vertices))
            for axis in range(3)]


def facet_plane_segments(vertices, origin, normal):
    distances = [xyz_dot(normal, subtract_points(vertex, origin)) for vertex in vertices]
    edge_indices = ((0, 1), (1, 2), (2, 0))
    if all(distance == 0 for distance in distances):
        return [(vertices[i], vertices[j]) for i, j in edge_indices]
    if min(distances) > 0 or max(distances) < 0:
        return []
    hits = {vertex for vertex, distance in zip(vertices, distances, strict=True) if distance == 0}
    for i, j in edge_indices:
        a, b = distances[i], distances[j]
        if a * b < 0:
            ratio = a / (a - b)
            hits.add(tuple(x + ratio * (y - x)
                           for x, y in zip(vertices[i], vertices[j], strict=True)))
    return [(min(hits), max(hits))] if hits else []


def source_physical_segments(source, originals, source_bounds, domain, axis):
    original = originals[source][1]
    origin, second, third = (vertex[:3] for vertex in original)
    normal = xyz_cross(subtract_points(second, origin), subtract_points(third, origin))
    physical = {tuple(sorted(edge)) for edge in zip(domain, domain[1:] + domain[:1], strict=True)}
    for other, bounds in source_bounds.items():
        if other == source or any(high < low_other or high_other < low
                                  for (low, high), (low_other, high_other) in
                                  zip(source_bounds[source], bounds, strict=True)):
            continue
        vertices = [vertex[:3] for vertex in originals[other][1]]
        for segment in facet_plane_segments(vertices, origin, normal):
            projected = tuple(project_facet_point(vertex, axis) for vertex in segment)
            clipped = clip_segment(projected, domain)
            if clipped is not None:
                physical.add(tuple(sorted(clipped)))
    return physical


def physical_contact_points(segments):
    points = {point for segment in segments for point in segment}
    origin = (0, 0)
    for (a, b), (c, d) in combinations(segments, 2):
        first, second = subtract_points(b, a), subtract_points(d, c)
        denominator = cross2(origin, first, second)
        if denominator == 0:
            continue
        offset = subtract_points(c, a)
        t = cross2(origin, offset, second) / denominator
        u = cross2(origin, offset, first) / denominator
        if 0 <= t <= 1 and 0 <= u <= 1:
            points.add(tuple(x + t * v for x, v in zip(a, first, strict=True)))
    return points


def shell_contains(shell, point):
    planes = shell_planes(shell, point)

    # A direction must miss edges and faces coplanar with the starting point.
    # On (1, n, n²), each face and its three edges can rule out at most eight n values.
    for n in range(1, 8 * len(planes) + 2):
        direction = (1, n, n * n)
        parity = shell_ray_parity(planes, direction)
        if parity is not None:
            return parity
    raise ValueError('Rust result shell containment could not be certified')


def shell_planes(shell, point):
    planes = []
    for a, b, c in shell:
        ab, ac = subtract_points(b, a), subtract_points(c, a)
        offset = subtract_points(point, a)
        normal = xyz_cross(ab, ac)
        distance = xyz_dot(normal, offset)
        if distance == 0:
            axis = source_projection((a, b, c))
            x, y, z, p = (project_facet_point(vertex, axis) for vertex in (a, b, c, point))
            if all(cross2(start, end, p) * cross2(x, y, z) >= 0
                   for start, end in ((x, y), (y, z), (z, x))):
                raise ValueError('Rust result contains touching closed shells')
        planes.append((ab, ac, offset, normal, distance))
    return planes


def shell_ray_parity(planes, direction):
    hits = 0
    for ab, ac, offset, normal, distance in planes:
        denominator = -xyz_dot(normal, direction)
        if denominator == 0 and distance == 0:
            return None
        if denominator == 0 or distance * denominator <= 0:
            continue
        u = xyz_dot(offset, xyz_cross(direction, ac))
        v = xyz_dot(direction, xyz_cross(offset, ab))
        weights = (u * denominator, v * denominator, (denominator - u - v) * denominator)
        if min(weights) < 0:
            continue
        if min(weights) == 0:
            return None
        hits += 1
    return hits % 2 == 1


def verify_shell_nesting(triangles):
    shells = connected_shells(triangles)
    for shell, _ in shells:
        point = shell[0][0]
        depth = sum(shell_contains(other, point) for other, bounds in shells
                    if other is not shell and all(low <= coordinate <= high
                                                 for coordinate, (low, high) in zip(point, bounds, strict=True)))
        volume = sum(map(signed_volume_term, shell))
        if volume == 0 or (volume < 0) != (depth % 2 == 1):
            raise ValueError('Rust result shell winding disagrees with its containment depth')


def connected_shells(triangles):
    neighbours = shell_neighbours(triangles)
    unseen = set(range(len(triangles)))
    shells = []
    while unseen:
        pending = [unseen.pop()]
        shell = []
        while pending:
            index = pending.pop()
            shell.append(triangles[index])
            for neighbour in neighbours[index]:
                if neighbour in unseen:
                    unseen.remove(neighbour)
                    pending.append(neighbour)
        vertices = [point for face in shell for point in face]
        shells.append((shell, bounds_xyz(vertices)))
    return shells


def shell_neighbours(triangles):
    neighbours = [[] for _ in triangles]
    edges = {}
    for index, (a, b, c) in enumerate(triangles):
        for pair in ((a, b), (b, c), (c, a)):
            neighbour = edges.setdefault(tuple(sorted(pair)), index)
            if neighbour != index:
                neighbours[index].append(neighbour)
                neighbours[neighbour].append(index)
    return neighbours


def verify_closed_surface(triangles):
    incidence, sectors = triangle_incidence(triangles)
    if any(sorted(uses) != [False, True] for uses in incidence.values()):
        raise ValueError('Rust result candidate is not a closed oriented surface')
    for neighbours in sectors.values():
        verify_link(neighbours, boundary=False)
    verify_shell_nesting(triangles)


def physical_witness(witness, cells, incidence, sectors, protected, require_source_region):
    for point in protected - sectors.keys():
        if any(all(cross2(a, b, point) >= 0 for a, b in
                   zip(cell, cell[1:] + cell[:1], strict=True)) for cell in cells):
            raise ValueError('Rust result witness lost a protected point')
    physical = [tuple(evidence_points(segment, size=2)) for segment in witness['physicalSegments']]
    for segment in physical:
        require_source_region(segment)
        for cell in cells:
            clipped = clip_segment(segment, cell)
            if clipped is not None:
                verify_physical_segment(clipped, incidence, sectors)
    return physical


def certified_triangles(witness, source, originals, source_bounds):
    original = originals[source][1]
    axis = source_projection(original)
    a, b, c = (project_facet_point(vertex, axis) for vertex in original)
    winding = cross2(a, b, c)
    sides = ((a, b), (b, c), (c, a))

    def require_source_region(points):
        if any(cross2(first, last, point) * winding < 0
               for point in points for first, last in sides):
            raise ValueError('Rust result witness point lies outside its original facet')

    cells, triangles = classified_witness_regions(witness, require_source_region)
    incidence, sectors = triangle_incidence(triangles)
    protected = {point for point in evidence_points(witness['protectedPoints'])}
    require_source_region(protected)
    physical = physical_witness(witness, cells, incidence, sectors, protected, require_source_region)
    edges = {tuple(sorted(side)) for side in sides}
    if not edges.issubset(tuple(sorted(segment)) for segment in physical):
        raise ValueError('Rust result witness omitted a physical source edge')
    if any(point not in protected for segment in physical for point in segment):
        raise ValueError('Rust result witness omitted a protected physical endpoint')
    domain = [a, b, c] if winding > 0 else [c, b, a]
    expected_segments = source_physical_segments(source, originals, source_bounds, domain, axis)
    if {tuple(sorted(segment)) for segment in physical} != expected_segments:
        raise ValueError('Rust result physical segments disagree with original facet sections')
    if protected != physical_contact_points(expected_segments):
        raise ValueError('Rust result protected points disagree with original physical contacts')
    verify_contact_stars(witness['contactStars'], incidence, sectors, protected)
    return Counter(tuple(sorted(triangle)) for triangle in triangles)


def classified_witness_regions(witness, require_source_region):
    cells = [evidence_points(cell, minimum=3) for cell in witness['classifiedCells']]
    expected = exact_rational(witness['twiceArea'])
    if expected <= 0 or not cells or any(twice_area(cell) <= 0 for cell in cells):
        raise ValueError('Rust result contains an invalid classified witness area')
    triangles = [evidence_points(triangle, size=3) for triangle in witness['outputTriangles']]
    for polygon in cells + triangles:
        require_source_region(polygon)
    if not triangles or any(twice_area(triangle) <= 0 for triangle in triangles):
        raise ValueError('Rust result contains an invalid witness triangle')
    if expected != sum(map(twice_area, cells)) or expected != sum(map(twice_area, triangles)):
        raise ValueError('Rust result witness areas disagree')
    for cell in cells:
        if any(a == b or any(cross2(a, b, point) < 0 for point in cell)
               for a, b in zip(cell, cell[1:] + cell[:1], strict=True)):
            raise ValueError('Rust result witness contains a nonconvex classified cell')
    require_nonoverlapping(cells)
    require_nonoverlapping(triangles)
    shared = sum(intersection_twice_area(triangle, cell)
                 for triangle in triangles for cell in cells)
    if shared != expected:
        raise ValueError('Rust result witness regions disagree')
    return cells, triangles


def signed_volume_term(triangle):
    a, b, c = triangle
    return (a[0] * (b[1] * c[2] - b[2] * c[1])
            + a[1] * (b[2] * c[0] - b[0] * c[2])
            + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6


def verify_candidate(source_file, mesh_file, witness_file):
    lines = mesh_file.read_text(encoding='utf-8').splitlines()
    if not 1 <= len(lines) - 1 <= 512 or lines[0] != f'meridian-exact-facets-v1 {len(lines) - 1}':
        raise ValueError('Rust result has invalid candidate triangle count')
    originals = {}
    for line in source_file.read_text(encoding='utf-8').splitlines()[1:]:
        source, style, corners = facet_record(line)
        originals[source] = (style, corners)
    source_bounds = {source: bounds_xyz(corners) for source, (_, corners) in originals.items()}
    emitted = defaultdict(Counter)
    volume = Fraction(0)
    geometry = []
    for line in lines[1:]:
        source, style, corners = facet_record(line)
        original_style, original = originals[source]
        if style != original_style:
            raise ValueError('Rust result candidate changed its source style')
        emitted[source][projected_triangle(original, corners)] += 1
        volume += signed_volume_term(corners)
        geometry.append([corner[:3] for corner in corners])
    certificate = json.loads(witness_file.read_bytes())
    if volume <= 0 or exact_rational(certificate['exactVolume']) != volume:
        raise ValueError('Rust result exact volume disagrees with the candidate geometry')
    validate_candidate_witnesses(certificate, emitted, originals, source_bounds)
    verify_closed_surface(geometry)


def validate_candidate_witnesses(certificate, emitted, originals, source_bounds):
    if not isinstance(certificate['witnesses'], list) or not certificate['witnesses']:
        raise ValueError('Rust result has no candidate witnesses')
    certified = {}
    for witness in certificate['witnesses']:
        source = tuple(witness['source'])
        if source in certified:
            raise ValueError('Rust result repeats a candidate witness')
        if source not in emitted:
            raise ValueError('Rust result witness has no emitted source facet')
        certified[source] = certified_triangles(witness, source, originals, source_bounds)
    if emitted != certified:
        raise ValueError('Rust result candidate and witnesses disagree')


def verify_result_files(project, results, terminal, binding_file):
    frozen_files = {
        'EXECUTION-BINDING.json': binding_file,
        'ORIGINAL-BINDINGS.json': project / 'crates/meridian-geometry/fixtures/ORIGINAL-BINDINGS.json',
        'WHOLE-FIVE-CRITERIA.json': project / 'crates/meridian-geometry/integration/WHOLE-FIVE-CRITERIA.json',
    }
    expected = {*frozen_files, 'TERMINAL.json'}
    for name, source in frozen_files.items():
        if digest(results / name) != digest(source):
            raise ValueError('Rust result differs from verified binding: ' + name)
    for row in terminal['cases']:
        ident = row['id']
        case = ident + '-CASE.json'
        expected.add(case)
        if json.loads((results / case).read_bytes()) != row:
            raise ValueError('Rust result differs from its terminal case: ' + ident)
        if row['completeCandidateReturned']:
            mesh = ident + '-UNQUALIFIED-CANDIDATE.facets'
            witnesses = ident + '-WITNESSES.json'
            expected.update((mesh, witnesses))
            verify_candidate(project / 'crates/meridian-geometry/fixtures' / (ident + '.facets'),
                             results / mesh, results / witnesses)
    found = {path.name for path in results.iterdir()
             if path.is_file() and not path.is_symlink()}
    if found != expected or len(list(results.iterdir())) != len(expected):
        raise ValueError('Rust result files disagree with its terminal')


def execute(project, source_binding, binary, output):
    project = project.resolve(strict=True)
    binary = binary.resolve(strict=True)
    source_binding = source_binding.resolve(strict=True)
    manifest_bytes = source_binding.read_bytes()
    source_hash = hashlib.sha256(manifest_bytes).hexdigest()
    manifest = json.loads(manifest_bytes)
    head, tree = verify_source(project, manifest)
    exports = verify_original_exports(project)
    if output.exists() or not output.is_absolute() or output != output.resolve():
        raise ValueError('Need a new absolute physical output directory')
    output.mkdir(mode=0o700)
    binary_hash = digest(binary)
    binding = {'sourceHead': head, 'sourceTree': tree, 'sourceManifestSHA256': source_hash,
               'binary': str(binary), 'binarySHA256': binary_hash,
               'helperSHA256': digest(Path(__file__).resolve()),
               'sourceFiles': manifest['files'],
               'declaredBodies': 25, 'originalCaseCount': 5,
               'limits': {'operations': 2000000, 'storageMemberships': 100000,
                          'rationalBits': 4096, 'candidateTriangles': 512},
               'scope': 'One changed Rust original-five construction and dependent candidate checks',
               'fleetBaseline': {'ships': 23, 'shipTotal': 162, 'stations': 4, 'stationTotal': 6}}
    binding_file = output / 'EXECUTION-BINDING.json'
    save(binding_file, binding)
    binding_hash = digest(binding_file)
    results = output / 'results'
    command = [str(binary), '--out', str(results), '--binding', str(binding_file)]
    started = time.monotonic_ns()
    with (output / 'stdout.log').open('xb') as stdout, (output / 'stderr.log').open('xb') as stderr:
        process = subprocess.Popen(command, cwd=project, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr)
        start = {'event': 'ACTUAL_RUST_ORIGINAL_FIVE_START', 'pid': process.pid, 'parentPID': os.getpid(),
                 'argv': command, 'monotonicStartedNanoseconds': started,
                 'sourceHead': head, 'sourceTree': tree, 'sourceManifestSHA256': source_hash,
                 'binarySHA256': binary_hash, 'executionBindingSHA256': binding_hash,
                 'out': str(output)}
        save(output / 'ACTUAL-START.json', start)
        print(json.dumps(start), flush=True)
        code = process.wait()
    elapsed = time.monotonic_ns() - started
    terminal_file = results / 'TERMINAL.json'
    terminal = None
    postflight_error = None
    try:
        terminal = json.loads(terminal_file.read_bytes())
        validate_terminal(terminal, code, exports)
        if (digest(binding_file) != binding_hash
                or digest(results / binding_file.name) != binding_hash):
            raise ValueError('Execution binding changed since process launch')
        verify_result_files(project, results, terminal, binding_file)
        unchanged = digest(binary) == binary_hash and digest(source_binding) == source_hash
        verify_source(project, manifest)
    except (OSError, ValueError, KeyError, TypeError, IndexError, AttributeError, ZeroDivisionError) as error:
        unchanged = False
        postflight_error = str(error)
    owner_exit = code if unchanged else 2
    record = {'exitCode': owner_exit, 'rustExitCode': code,
              'monotonicElapsedNanoseconds': elapsed,
              'inputsAndBinaryUnchanged': unchanged, 'postflightError': postflight_error,
              'actualRustTerminal': terminal, 'sourceHead': head, 'sourceTree': tree,
              'noRetry': True, 'all171Accepted': False, 'nativeAcceptance': False}
    save(output / 'OWNER-TERMINAL.json', record)
    artifacts = {str(path.relative_to(output)): {'sha256': digest(path), 'bytes': path.stat().st_size}
                 for path in sorted(output.rglob('*')) if path.is_file()}
    save(output / 'ARTIFACTS.json', {'files': artifacts, 'sourceHead': head, 'sourceTree': tree})
    print(json.dumps({'event': 'ACTUAL_RUST_ORIGINAL_FIVE_TERMINAL', 'exitCode': owner_exit,
                      'terminalSHA256': digest(output / 'OWNER-TERMINAL.json'),
                      'artifactManifestSHA256': digest(output / 'ARTIFACTS.json')}), flush=True)
    return owner_exit


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--project', type=Path, required=True)
    parser.add_argument('--source-binding', type=Path, required=True)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    sys.exit(execute(args.project, args.source_binding, args.binary, args.out))
