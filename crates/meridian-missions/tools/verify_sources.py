"""Verify frozen Lua inputs/provenance without compiling or executing a game/interpreter."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
CORPUS_SHA = '3da46b069b5175fe5c5e4a9831fdac391c4de6b4bffe4259132c99800c9929d9'
REVISION = 'a11fe16924d87d06021816f9037952afcbac08db'


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def read_json(path: Path):
    return json.loads(path.read_bytes())


def contained(root: Path, name: str) -> Path:
    path = (root / name).resolve(strict=True)
    if not path.is_relative_to(root.resolve()) or not path.is_file():
        raise ValueError('Non-local artifact path')
    return path


def check_workspace_metadata(path: Path) -> dict:
    metadata = read_json(path)
    expected = {name: f'crates/{name}/Cargo.toml' for name in (
        'meridian-core', 'meridian-desktop', 'meridian-geometry', 'meridian-hull-tool',
        'meridian-import', 'meridian-mission-content', 'meridian-missions',
    )}
    members = metadata['workspace_members']
    packages = {package['id']: package for package in metadata['packages']}
    if len(members) != len(expected) or len(set(members)) != len(expected):
        raise ValueError('Joined workspace must contain exactly seven Meridian members, no vendors')
    defaults = metadata['workspace_default_members']
    if len(defaults) != len(expected) or set(defaults) != set(members):
        raise ValueError('Joined default selection must cover all seven Meridian members')
    root = Path(metadata['workspace_root']).resolve()
    names = set()
    for member in members:
        package = packages[member]
        name = package['name']
        if name not in expected or Path(package['manifest_path']).resolve() != root / expected[name]:
            raise ValueError('Unexpected joined workspace member or manifest path: ' + name)
        names.add(name)
    if names != set(expected):
        raise ValueError('Missing or duplicate joined workspace package name')
    return {'members': sorted(names), 'defaultMembers': sorted(names),
            'metadataSHA256': sha(path.read_bytes()),
            'scope': 'Supplied Cargo metadata membership only; not compilation or execution'}


def verify_shared_lock() -> dict:
    workspace = ROOT.parents[1]
    catalogue = read_json(ROOT / 'notices/shared-lock/RESOLVED-DEPENDENCIES.json')
    lock_bytes = (workspace / 'Cargo.lock').read_bytes()
    if sha(lock_bytes) != catalogue['binding']['lockSHA256']:
        raise ValueError('Shared-lock notice catalogue is stale')
    locked = tomllib.loads(lock_bytes.decode())['package']
    lock_ids = {(row['name'], row['version']): row for row in locked}
    rows = catalogue['dependencies'] + catalogue['workspaceMembers']
    if len(rows) != len(lock_ids) or {(r['name'], r['version']) for r in rows} != set(lock_ids):
        raise ValueError('Shared-lock notice identities differ')
    for member in catalogue['workspaceMembers']:
        path = contained(workspace, member['manifestPath'])
        if path != workspace / 'crates' / member['name'] / 'Cargo.toml':
            raise ValueError('Shared-lock workspace manifest path differs')
        if sha(path.read_bytes()) != member['manifestSHA256']:
            raise ValueError('Shared-lock workspace manifest changed: ' + member['name'])
    references = 0
    vendored = {}
    for dependency in catalogue['dependencies']:
        identity = (dependency['name'], dependency['version'])
        original = lock_ids[identity]
        if 'source' not in original:
            vendored[identity] = dependency
        references += verify_dependency_evidence(workspace, dependency, original)
    verify_vendor_catalogue(workspace, vendored)
    return {'lockIdentities': len(lock_ids), 'thirdPartyPackages': len(catalogue['dependencies']),
            'retainedReferences': references, 'scope': 'Factual source/notice custody, not legal or execution clearance'}


def verify_dependency_evidence(workspace, dependency, original):
    if original.get('source', '').startswith('registry+'):
        if dependency['source'] != original['source'] or dependency['archive']['sha256'] != original['checksum']:
            raise ValueError('Shared-lock archive/source identity differs')
    references = 0
    for section in ('notices', 'sourceEvidence', 'canonicalTerms'):
        for item in dependency.get(section, []):
            data = contained(workspace, item['file']).read_bytes()
            if sha(data) != item['sha256'] or len(data) != item.get('bytes', len(data)):
                raise ValueError('Shared-lock retained evidence changed: ' + item['file'])
            references += 1
    return references


def verify_vendor_catalogue(workspace, vendored):
    classification = read_json(ROOT / 'notices/shared-lock/VENDOR-CLASSIFICATION.json')
    patch = contained(ROOT, 'vendor/meridian.patch')
    if sha(patch.read_bytes()) != classification['patchSHA256']:
        raise ValueError('Shared-lock vendor patch differs')
    packages = classification['packages']
    classified = {(package['name'], package['version']): package for package in packages}
    if len(classified) != len(packages) or classified.keys() != vendored.keys():
        raise ValueError('Shared-lock vendor classification identities differ')
    for identity, package in classified.items():
        dependency = vendored[identity]
        manifest = contained(ROOT, f'vendor/{package["name"]}/Cargo.toml')
        if sha(manifest.read_bytes()) != dependency.get('effectiveManifestSHA256'):
            raise ValueError('Shared-lock effective vendor manifest differs: ' + package['name'])
        for item in package['files']:
            if sha(contained(workspace, item['path']).read_bytes()) != item['sha256']:
                raise ValueError('Retained vendor source changed: ' + item['path'])
            if item['classification'] == 'BYTE_IDENTICAL_UPSTREAM' and item['sha256'] != item['upstreamSHA256']:
                raise ValueError('Upstream source classification differs')


def verify_compatibility_corpus() -> tuple[int, int, int]:
    corpus = ROOT / 'tests/compat'
    if sha((corpus / 'MANIFEST.json').read_bytes()) != CORPUS_SHA:
        raise ValueError('Frozen G2 manifest changed')
    payloads = read_json(corpus / 'MANIFEST.json')['payloads']
    for item in payloads:
        raw = contained(corpus, item['path']).read_bytes()
        if (len(raw), sha(raw)) != (item['bytes'], item['sha256']):
            raise ValueError('Frozen G2 payload changed: ' + item['path'])
    cases = read_json(corpus / 'CASES.json')
    generated = (ROOT / 'tests/support/compat_cases.rs').read_text()
    if len(cases) != 139 or any(('run("' + row['id'] + '")') not in generated for row in cases):
        raise ValueError('Missing frozen named invocation')
    prelude = (ROOT / 'src/module_prelude.lua').read_bytes()
    compiled = (corpus / 'lua/modules-closed-cache.lua').read_bytes()
    if compiled[:compiled.index(b'\n-- ')] != prelude:
        raise ValueError('Original closed-module prelude differs from independent fixture')
    return len(payloads), len(cases), len(prelude)


def verify_retained_sources() -> int:
    notices = read_json(ROOT / 'notices/DEPENDENCIES.json')['dependencies']
    for dependency in notices:
        for notice in dependency['notices']:
            if sha(contained(ROOT, notice['file']).read_bytes()) != notice['sha256']:
                raise ValueError('Retained dependency notice mismatch')
    verify_retained_vendor_patch()
    for path in (ROOT / 'src').rglob('*.rs'):
        if re.search(r'\bunsafe\s*(?:\{|fn\b|impl\b|extern\b)', path.read_text()):
            raise ValueError('Direct unsafe code in primary runtime crate')
    for path in ROOT.rglob('*.json'):
        read_json(path)
    for path in ROOT.rglob('*.toml'):
        tomllib.loads(path.read_text())
    return len(notices)


def verify_retained_vendor_patch():
    vendor = read_json(ROOT / 'VENDOR.json')
    if sha(contained(ROOT, vendor['patch']['path']).read_bytes()) != vendor['patch']['sha256']:
        raise ValueError('Dependency patch mismatch')
    for dependency in vendor['dependencies']:
        for item in dependency['changes']:
            raw = contained(ROOT / 'vendor' / dependency['package'], item['path']).read_bytes()
            if sha(raw) != item['retainedSHA256']:
                raise ValueError('Patched upstream source changed')


def verify_original_sources(reference: Path | None) -> int:
    source = read_json(ROOT / 'SOURCE.json')
    if reference is None:
        return 0
    directory = reference.resolve(strict=True)
    if not directory.is_dir():
        raise ValueError('Reference object database must be a directory')
    for item in source['references']:
        if not re.fullmatch(r'Sources/[A-Za-z0-9_./-]+', item['path']) or '..' in item['path'].split('/'):
            raise ValueError('Non-selected source path')
        raw = subprocess.check_output(
            ['git', '--no-pager', 'show', '--no-ext-diff', '--no-textconv', REVISION + ':' + item['path']],
            cwd=directory,
        )
        if (len(raw), sha(raw)) != (item['bytes'], item['sha256']):
            raise ValueError('Pinned original source changed')
    return len(source['references'])


def verify(reference: Path | None) -> dict:
    payloads, cases, prelude_bytes = verify_compatibility_corpus()
    notices = verify_retained_sources()
    checked = verify_original_sources(reference)
    shared_lock = verify_shared_lock()
    return {'sharedLock': shared_lock, 'status': 'SOURCE_ARTIFACT_CHECK_PASS_ONLY', 'corpusPayloads': payloads,
            'frozenInvocationsAuthored': cases, 'noticePackages': notices,
            'originalSourcesChecked': checked, 'modulePreludeBytes': prelude_bytes,
            'nativeCompilerTestsClippyCoverage': 'UNRUN; existing owner execution required'}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reference', type=Path)
    parser.add_argument('--workspace-metadata', type=Path,
                        help='Check supplied Root-joined Cargo metadata for seven exact members')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    result = verify(args.reference)
    if args.workspace_metadata is not None:
        result['joinedWorkspace'] = check_workspace_metadata(args.workspace_metadata)
    result = json.dumps(result, indent=2) + '\n'
    if args.report is not None:
        args.report.write_text(result)
    print(result, end='')


if __name__ == '__main__':
    main()
