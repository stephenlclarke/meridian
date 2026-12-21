"""Freeze original authored pack bytes from the immutable reference, never a live WIP tree."""
import argparse
import hashlib
import json
import re
import struct
import subprocess
import tomllib
from pathlib import Path

REVISION = 'a11fe16924d87d06021816f9037952afcbac08db'
TREE = '68fec574df12ddf74acb14747e0dd6839f478642'
PREFIX = 'Sources/L337Core/Resources/ScriptPacks/'
MANIFEST_NAME = 'manifest.toml'
GEOMETRY_PINS = {
    'l337-consented-survey': 'NativeOriginalSurvey.swift',
    'l337-corridor-defence': 'OriginalCorridorDefence.swift',
    'l337-custody-rescue': 'NativeOriginalRescueJourney.swift',
    'l337-glass-meridian': 'NativeGlassMeridian.swift',
    'l337-identified-salvage': 'NativeIdentifiedSalvage.swift',
    'l337-induction-crew-log': 'NativeWayfarerInductionCrewLogPack.swift',
    'l337-induction-utility': 'NativeWayfarerInductionUtilityPack.swift',
    'l337-isolation-work-source': 'NativeIsolationWorkSource.swift',
    'l337-orbital-outlook': 'NativeOrbitalOutlookJourney.swift',
    'l337-record-recovery': 'WayfarerRecordRecovery.swift',
    'l337-verified-warrant': 'OriginalVerifiedWarrant.swift',
    'l337-wayfarer-seed-ark': 'NativeWayfarerInductionArkPack.swift',
}
REFERENCES = [
    'Sources/L337Core/' + name for name in [
        'ScriptPack.swift', 'ScriptValue.swift', 'ScriptModules.swift', 'ScriptNPCAssets.swift',
        'PackValidation.swift', 'MissionPack.swift', 'ScriptBundledPacks.swift',
        'NativeFlightReception.swift', 'NativeSafeGunneryState.swift',
        'NativeC01Props.swift', 'NativeC01ClinicCradle.swift',
    ]
]


def literal(value):
    """These generated identifiers and paths are ASCII Rust/JSON string literals."""
    assert value.isascii()
    return json.dumps(value)


def digest_literal(value):
    return 'Sha256Digest([' + ', '.join('0x' + value[i:i+2] for i in range(0, 64, 2)) + '])'


def resource_limit(path):
    if path == 'native-props/maintenance-cradle.json':
        return 1048576
    return 4194304 if path.startswith('native-props/') else 262144


def model_textures(raw, declaration, digest):
    model = json.loads(raw)
    assert digest == declaration['sha256']
    assert model['source'] == declaration['source'] and model['license'] == declaration['license'] == 'MIT'
    assert model['source'].startswith('Original ')
    return {texture['asset'] for texture in model.get('textures', [])}


def prop_textures(raw):
    prop = json.loads(raw)
    textures = set()
    for key in ['design', 'nativeDesign']:
        design = prop[key]
        assert design['license'] == 'MIT'
        assert design['source'].startswith(('Original ', 'Same original '))
        textures.update(texture['asset'] for texture in design.get('textures', []))
    return textures


def resource_role(path, relative, raw, digest, entry, modules, models):
    if relative == MANIFEST_NAME:
        return 'Manifest', set()
    if relative == entry:
        return 'LuaEntry', set()
    if relative in modules:
        return 'LuaModule', set()
    if relative in models:
        return 'Model', model_textures(raw, models[relative], digest)
    if relative.startswith('native-props/') and relative.endswith('.json'):
        return 'NativeProp', prop_textures(raw)
    if relative.endswith('.md'):
        return 'Documentation', set()
    raise ValueError('Unclassified resource: ' + path)


def import_resources(read, pin, paths, folder, destination, manifest, modules):
    prefix = PREFIX + folder + '/'
    models = {item['path']: item for item in manifest.get('models', [])}
    bindings = []
    resources = []
    textures = set()
    for path in paths:
        if not path.startswith(prefix):
            continue
        relative = path[len(prefix):]
        raw = read(path)
        assert raw and len(raw) <= resource_limit(relative), path
        raw.decode('utf-8')
        assert b'\0' not in raw
        target = destination / 'packs' / folder / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(raw)
        binding = pin(path)
        binding['destination'] = target.relative_to(destination).as_posix()
        bindings.append(binding)
        role, resource_textures = resource_role(path, relative, raw, binding['sha256'], manifest['module'], modules, models)
        textures.update(resource_textures)
        resources.append({'path': relative, 'role': role, 'sha256': binding['sha256']})
    return bindings, resources, sorted(textures)


def pack_geometry(manifest):
    geometry = {'asset:' + item['id'] for item in manifest.get('models', [])}
    for npc in manifest.get('npcs', []):
        geometry.add(npc['model'])
        geometry.update(component['model'] for component in npc.get('components', []))
    return sorted(geometry)


def geometry_digest(read, folder, definition):
    source = 'Sources/L337Core/' + GEOMETRY_PINS[folder]
    text = read(source).decode()
    assert definition in text
    matches = re.findall(r'static let digest = "([0-9a-f]{64})"', text)
    assert len(matches) == 1, source
    return matches[0], source


def text_digest(read, folder, module, modules):
    prefix = PREFIX + folder + '/'
    framed = bytearray()
    for name in [MANIFEST_NAME, module] + sorted(modules):
        raw = read(prefix + name)
        encoded = name.encode()
        framed += b'\x05' + struct.pack('<I', len(encoded)) + encoded + b'\x03' + struct.pack('<q', len(raw)) + raw
    digest = hashlib.sha256(framed).hexdigest()
    if folder == 'l337-flight-reception':
        assert digest == 'bc01834e04f87816c8021b76fabe3d9b8f3af394ff8fcd420c4b7c3acf1350d4'
    if folder == 'l337-safe-gunnery':
        assert digest == '4e55aeba14211b7b064088f1248602161a53c728f5447f1bd29a3f7cec6f81d7'
    return digest


def import_pack(read, pin, paths, folder, destination):
    manifest_path = PREFIX + folder + '/' + MANIFEST_NAME
    m = tomllib.loads(read(manifest_path).decode('utf-8'))
    assert m['schemaVersion'] == m['missionAPI'] == 2
    assert m['minimumEngine'] == '2.0.0' and m['license'] == 'MIT'
    assert set(m['environments']) <= {'space', 'orbital-station'}
    definition = m['id'] + '/' + m['mission']['id']
    modules = {item['path'] for item in m.get('modules', [])}
    geometry = pack_geometry(m)
    bindings, resources, textures = import_resources(read, pin, paths, folder, destination, m, modules)
    if geometry:
        legacy_digest, digest_source = geometry_digest(read, folder, definition)
        digest_basis = 'OriginalGeometryRequired'
        reference = digest_source
    else:
        legacy_digest = text_digest(read, folder, m['module'], modules)
        digest_source = 'Sources/L337Core/ScriptPack.swift + Sources/L337Core/ScriptValue.swift'
        digest_basis = 'TextResources'
        reference = None
    scope = {'generated-couriers': 'HistoricalReference', 'guiding-light': 'OriginalOptional'}.get(folder, 'Original')
    pack = {'folder': folder, 'namespace': m['id'], 'mission': m['mission']['id'],
            'definition': definition, 'version': m['version'], 'priority': m['priority'],
            'schema_version': m['schemaVersion'], 'mission_api': m['missionAPI'],
            'legacy_minimum_engine': m['minimumEngine'], 'entry_path': m['module'],
            'capabilities': m['capabilities'], 'resources': resources, 'scope': scope,
            'geometry_references': geometry, 'texture_references': textures,
            'expected_legacy_digest': legacy_digest, 'digest_basis': digest_basis,
            'digest_source': digest_source}
    return pack, bindings, reference


def emit_pack(rust, p):
    rust.append('    Pack {')
    for key in ['folder', 'namespace', 'mission', 'definition', 'version', 'legacy_minimum_engine', 'entry_path', 'digest_source']:
        rust.append('        ' + key + ': ' + literal(p[key]) + ',')
    for key in ['priority', 'schema_version', 'mission_api']:
        rust.append('        ' + key + ': ' + str(p[key]) + ',')
    rust.extend([
        '        scope: Scope::' + p['scope'] + ',',
        '        expected_legacy_digest: ' + digest_literal(p['expected_legacy_digest']) + ',',
        '        digest_basis: DigestBasis::' + p['digest_basis'] + ',',
    ])
    for key in ['capabilities', 'geometry_references', 'texture_references']:
        rust.append('        ' + key + ': &[' + ', '.join(literal(v) for v in p[key]) + '],')
    rust.append('        required_paths: &[' + ', '.join(literal(r['path']) for r in p['resources']) + '],')
    rust.append('        resources: &[')
    for r in p['resources']:
        file_path = '../packs/' + p['folder'] + '/' + r['path']
        rust.extend(['            Resource {', '                path: ' + literal(r['path']) + ',',
                     '                bytes: include_bytes!(' + literal(file_path) + '),',
                     '                kind: ResourceKind::' + r['role'] + ',',
                     '                sha256: ' + digest_literal(r['sha256']) + ',', '            },'])
    rust.extend(['        ],', '    },'])


def render_registry(originals, historical):
    rust = ['// Generated by tools/import_frozen.py from the immutable original; do not hand edit.',
            'use crate::{DigestBasis, Pack, Resource, ResourceKind, Scope, Sha256Digest};', '']
    for collection, values in [('BUNDLED_PACKS', originals), ('HISTORICAL_REFERENCE_PACKS', historical)]:
        rust.append('pub static ' + collection + ": &[Pack<'static>] = &[")
        for p in values:
            emit_pack(rust, p)
        rust.extend(['];', ''])
    return '\n'.join(rust)


def import_source(source, destination):
    """Read exact Git blobs and emit frozen resources, typed records and their provenance."""
    if source.resolve() == (Path.home() / 'github/elite').resolve():
        raise ValueError('The human working checkout is not an import source')

    def git(*args):
        return subprocess.check_output(['git', *args], cwd=source)

    assert git('rev-parse', 'HEAD').decode().strip() == REVISION
    assert git('rev-parse', REVISION + '^{tree}').decode().strip() == TREE

    def read(path):
        return git('show', REVISION + ':' + path)

    def pin(path):
        b = read(path)
        return {'path': path, 'gitBlobSHA1': git('rev-parse', REVISION + ':' + path).decode().strip(),
                'bytes': len(b), 'sha256': hashlib.sha256(b).hexdigest()}

    paths = git('ls-tree', '-r', '--name-only', REVISION, PREFIX).decode().splitlines()
    roots = sorted({p[len(PREFIX):].split('/')[0] for p in paths})
    assert len(roots) == 43 and len(paths) == 95
    bindings = []
    packs = []
    reference_paths = set(REFERENCES)
    for folder in roots:
        pack, pack_bindings, reference = import_pack(read, pin, paths, folder, destination)
        packs.append(pack)
        bindings.extend(pack_bindings)
        if reference is not None:
            reference_paths.add(reference)
    assert len({p['definition'] for p in packs}) == 43
    originals = sorted([p for p in packs if p['scope'] != 'HistoricalReference'], key=lambda p: (p['priority'], p['definition']))
    historical = [p for p in packs if p['scope'] == 'HistoricalReference']
    (destination / 'src/generated.rs').write_text(render_registry(originals, historical), encoding='utf-8', newline='\n')
    license_bytes = read('LICENSE')
    (destination / 'notices/ORIGINAL-L337-MIT.txt').write_bytes(license_bytes)
    references = [pin(path) for path in sorted(reference_paths)]
    provenance = {'schemaVersion': 1, 'sourceRepository': 'https://github.com/stephenlclarke/l337',
                  'sourceRevision': REVISION, 'sourceTree': TREE, 'sourceLicense': pin('LICENSE'),
                  'files': bindings, 'referenceDefinitions': references, 'packs': packs,
                  'eligibility': {'canonicalOriginalPacks': 41, 'projectAuthoredOptionalPacks': 1,
                                  'historicalReferenceOnlyPacks': 1,
                                  'scope': 'Counts are source content/provider entries, not playable missions or 64-mission completion. No native host, catalogue geometry or textures are granted.'},
                  'digestSemantics': 'TextResources digests reproduce ScriptWire(name,length)+original bytes in original order. OriginalGeometryRequired values are exact Swift source pins; canonical original geometry must still be supplied and verified by the controller. Raw file hashes are never relabelled legacy pack digests.',
                  'rightsScope': 'Exact original Stephen Clarke MIT pack bytes and project-authored model resources only. No predecessor/Elite/Oolite mesh, bitmap, Lua or pack import. Existing original author-file, attribution and Apple SDK obligations remain; this is not blanket commercial clearance.'}
    (destination / 'SOURCE.json').write_text(json.dumps(provenance, indent=2) + '\n', encoding='utf-8', newline='\n')
    return len(originals), len(historical), len(bindings)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source-repo', required=True, type=Path)
    args = parser.parse_args()
    counts = import_source(args.source_repo, Path(__file__).resolve().parents[1])
    print(json.dumps({'bundled': counts[0], 'historicalReference': counts[1], 'frozenFiles': counts[2],
                      'compilerTests': 'UNRUN'}))


if __name__ == '__main__':
    main()
