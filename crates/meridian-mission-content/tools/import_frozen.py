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
        pack_prefix = PREFIX + folder + '/'
        manifest_path = pack_prefix + MANIFEST_NAME
        raw_manifest = read(manifest_path)
        m = tomllib.loads(raw_manifest.decode('utf-8'))
        assert m['schemaVersion'] == m['missionAPI'] == 2
        assert m['minimumEngine'] == '2.0.0' and m['license'] == 'MIT'
        assert set(m['environments']) <= {'space', 'orbital-station'}
        definition = m['id'] + '/' + m['mission']['id']
        pack_paths = [p for p in paths if p.startswith(pack_prefix)]
        modules = {x['path'] for x in m.get('modules', [])}
        models = {x['path']: x for x in m.get('models', [])}
        geometry = {'asset:' + x['id'] for x in m.get('models', [])}
        for npc in m.get('npcs', []):
            geometry.add(npc['model'])
            geometry.update(c['model'] for c in npc.get('components', []))
        geometry = sorted(geometry)
        resources = []
        texture_assets = set()
        for path in pack_paths:
            relative = path[len(pack_prefix):]
            b = read(path)
            if relative == 'native-props/maintenance-cradle.json':
                limit = 1048576
            else:
                limit = 4194304 if relative.startswith('native-props/') else 262144
            assert b and len(b) <= limit, path
            b.decode('utf-8')
            assert b'\0' not in b
            target = destination / 'packs' / folder / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(b)
            p = pin(path)
            p['destination'] = str(target.relative_to(destination))
            bindings.append(p)
            if relative == MANIFEST_NAME:
                role = 'Manifest'
            elif relative == m['module']:
                role = 'LuaEntry'
            elif relative in modules:
                role = 'LuaModule'
            elif relative in models:
                role = 'Model'
                model = json.loads(b)
                declaration = models[relative]
                assert p['sha256'] == declaration['sha256']
                assert model['source'] == declaration['source'] and model['license'] == declaration['license'] == 'MIT'
                assert model['source'].startswith('Original ')
                texture_assets.update(t['asset'] for t in model.get('textures', []))
            elif relative.startswith('native-props/') and relative.endswith('.json'):
                role = 'NativeProp'
                prop = json.loads(b)
                for design_key in ['design', 'nativeDesign']:
                    assert prop[design_key]['license'] == 'MIT'
                    assert prop[design_key]['source'].startswith(('Original ', 'Same original '))
                    texture_assets.update(t['asset'] for t in prop[design_key].get('textures', []))
            elif relative.endswith('.md'):
                role = 'Documentation'
            else:
                raise ValueError('Unclassified resource: ' + path)
            resources.append({'path': relative, 'role': role, 'sha256': p['sha256']})
        if geometry:
            digest_source = 'Sources/L337Core/' + GEOMETRY_PINS[folder]
            text = read(digest_source).decode()
            assert definition in text
            matches = re.findall(r'static let digest = "([0-9a-f]{64})"', text)
            assert len(matches) == 1, digest_source
            legacy_digest = matches[0]
            digest_basis = 'OriginalGeometryRequired'
            reference_paths.add(digest_source)
        else:
            framed = bytearray()
            for name in [MANIFEST_NAME, m['module']] + sorted(modules):
                b = read(pack_prefix + name)
                encoded = name.encode()
                framed += b'\x05' + struct.pack('<I', len(encoded)) + encoded + b'\x03' + struct.pack('<q', len(b)) + b
            legacy_digest = hashlib.sha256(framed).hexdigest()
            digest_basis = 'TextResources'
            digest_source = 'Sources/L337Core/ScriptPack.swift + Sources/L337Core/ScriptValue.swift'
            if folder == 'l337-flight-reception':
                assert legacy_digest == 'bc01834e04f87816c8021b76fabe3d9b8f3af394ff8fcd420c4b7c3acf1350d4'
            if folder == 'l337-safe-gunnery':
                assert legacy_digest == '4e55aeba14211b7b064088f1248602161a53c728f5447f1bd29a3f7cec6f81d7'
        if folder == 'generated-couriers':
            scope = 'HistoricalReference'
        else:
            scope = 'OriginalOptional' if folder == 'guiding-light' else 'Original'
        packs.append({'folder': folder, 'namespace': m['id'], 'mission': m['mission']['id'],
                      'definition': definition, 'version': m['version'], 'priority': m['priority'],
                      'schema_version': m['schemaVersion'], 'mission_api': m['missionAPI'],
                      'legacy_minimum_engine': m['minimumEngine'], 'entry_path': m['module'],
                      'capabilities': m['capabilities'], 'resources': resources, 'scope': scope,
                      'geometry_references': geometry, 'texture_references': sorted(texture_assets),
                      'expected_legacy_digest': legacy_digest, 'digest_basis': digest_basis,
                      'digest_source': digest_source})
    assert len({p['definition'] for p in packs}) == 43
    originals = sorted([p for p in packs if p['scope'] != 'HistoricalReference'], key=lambda p: (p['priority'], p['definition']))
    historical = [p for p in packs if p['scope'] == 'HistoricalReference']
    rust = ['// Generated by tools/import_frozen.py from the immutable original; do not hand edit.',
            'use crate::{DigestBasis, Pack, Resource, ResourceKind, Scope, Sha256Digest};', '']
    for collection, values in [('BUNDLED_PACKS', originals), ('HISTORICAL_REFERENCE_PACKS', historical)]:
        rust.append('pub static ' + collection + ": &[Pack<'static>] = &[")
        for p in values:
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
        rust.extend(['];', ''])
    (destination / 'src/generated.rs').write_text('\n'.join(rust))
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
    (destination / 'SOURCE.json').write_text(json.dumps(provenance, indent=2) + '\n')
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
