"""Verify source identities only; does not execute geometry or a compiler."""
from contextlib import contextmanager
import hashlib
import gzip
import json
import os
import re
import subprocess
import sys
import tempfile
from strip_budget_context import strip_context
from restore_live_runs import restore_runs
from restore_spatial_index import restore_spatial
from restore_section_control import restore_section_control
from pathlib import Path
from uuid import uuid4

SECTION_ARRANGEMENT_RS = "section_arrangement.rs"
SECTION_UPSTREAM = "https://github.com/stephenlclarke/meridian.git"
SECTION_REPLAY_REVISION = "a92cbd4ff2726db421f6774e4737fed8aab60f0d"
SECTION_PARENT_REVISION = "ca17759fccc176f79b594ce99fb2fbb1ed374c0c"
# Exact Git revisions requested by the archived section source verifier chain.
SECTION_SOURCE_PARENTS = (
    "116aaee6aca0783cd7e6ce150dbdca1644b7b0dd",
    "332a602d572706ab1d2b17df44ec47bb7b60a8d4",
    "41aae99bb2c0e76c21870502349e2bd894aace8f",
    "44bb43552432ceb66d8c175e08dc6380ed017273",
    "4f05cc94cb6a569204d6f6e819d2622e977dc5a1",
    "4fb8005923a04d4a47b6fe2005c093f9f64fdf62",
    "5602aee7fe4074eb75acd8ef92e618e6229f7b80",
    "5aa0bf9c7bfbd1b52bee2f6ea09c21d385032990",
    "692d43dc5c513df07d619d574a4db5efaafe8e2e",
    "6c9fcb1cf5fa929d0f5d3fe32e8a98331af55235",
    "82a79090e3c4d2160e0046f72d3fa8a01c6a46fe",
    "98470c1d4a6d926c4ff51215b28d93ae339f5d20",
    "9a9f13c9758ab3523f7dde5968daa4f957eacac1",
    "a52c225749a78996702f5691eaeb74284369ac5a",
    "a91b9157ba9a539bac92585f9fd1fae36760ce16",
    "c0e1b4b62bc0a64f35fe5a7ab9a061ecde869f27",
    "c776846ed1a7969a8a69f430869f413882cbd1de",
    "cd0a0c3364881462c76f249bf0d15b99c1c074c2",
    "da8c31603b1377ca6b5a22928c1d8c7dcae61766",
    "dd7451091fdb3636768a3504caf91c9547f94fad",
    "e2341aa5dac054524ebae9175d8498ee1f3450cc",
    "f501cc296fec087508e12761d5957ad71e49acfc",
    "fef66ce291b2f1ea5c063cf329e143774e8870e1",
)
SECTION_ARCHIVES = (
    (SECTION_REPLAY_REVISION, "refs/tags/archive/meridian-2026-12-17/feat/rust-geometry-join"),
    # The historical checks also read independent source parents outside the section branch.
    (SECTION_PARENT_REVISION, "refs/tags/archive/meridian-geometry/section-source-parents-ca17759f"),
)

CRATE = Path(__file__).resolve().parents[1]
REPO = CRATE.parents[1]
PARENT = "44bb43552432ceb66d8c175e08dc6380ed017273"


def original(relative):
    return subprocess.check_output(
        ["git", "-C", str(REPO), "show", f"{PARENT}:crates/meridian-geometry/{relative}"]
    )


def normalized(value):
    return re.sub(r"\s+", "", value)


def verify_context_snapshots():
    context_parent = "41aae99bb2c0e76c21870502349e2bd894aace8f"
    for relative in ["adapter.rs", "budget.rs", "certificate.rs", SECTION_ARRANGEMENT_RS, "sections.rs", "region.rs", "bin/original_five.rs"]:
        snapshot = CRATE / "fixtures/adapter-context-reference" / ("before-" + relative.replace("/", "-"))
        expected = subprocess.check_output(["git", "-C", str(REPO), "show", f"{context_parent}:crates/meridian-geometry/src/{relative}"])
        assert snapshot.read_bytes() == expected


def verify_frozen_fixtures():
    for directory in [CRATE / "fixtures", *sorted((CRATE / "fixtures").glob("*-reference"))]:
        frozen = directory / "FROZEN.json"
        if not frozen.exists():
            continue
        for name, pin in json.loads(frozen.read_text())["files"].items():
            path = directory / name
            data = path.read_bytes() if path.exists() else gzip.decompress(path.with_name(path.name + ".gz").read_bytes())
            assert hashlib.sha256(data).hexdigest() == pin["sha256"], name
            if "bytes" in pin:
                assert len(data) == pin["bytes"], name


def verify_shared_sources():
    control = CRATE / "fixtures/section-reference"
    assert (control / "before-certificate.rs").read_text() == (
        original("src/certificate.rs").decode().split("#[cfg(test)]")[0].rstrip() + "\n"
    )
    freeze = json.loads((control / "FROZEN.json").read_text())
    for relative in [*freeze["unchangedSharedAuthority"], "src/pruning.rs", "tests/adapter.rs", "tests/original_inputs.rs"]:
        if relative not in ["src/adapter.rs", "src/budget.rs"]:
            assert restore_section_control(Path(relative).name, (CRATE / relative).read_text()).encode() == original(relative), relative


def verify_accounted_arrangement():
    expected = original("src/arrangement.rs").decode()
    start = expected.index("pub type Segment =")
    end = expected.index("#[derive(Debug)]\nstruct Run")
    expected = expected[:start] + expected[end:]
    expected = expected.replace(
        "use crate::{Budget, Failure, FailureKind, Point2, Rational, integer};",
        "use crate::{Arrangement, ArrangementWork, Budget, Cell, Failure, FailureKind, Point2, Rational, Segment, integer,};",
    ).replace("pub fn build<F>(", "pub(crate) fn build_accounted<F>(")
    old_callback = """                if !visible(&sample, b)? {
                    continue;
                }"""
    new_callback = """                let exposed = b.with_retained(
                    base + 16 * (members + levels.len() + following.len() + active.len() + 1),
                    |local| visible(&sample, local),
                )?;
                if !exposed {
                    continue;
                }"""
    assert expected.count(old_callback) == 1
    expected = expected.replace(old_callback, new_callback)
    actual = strip_context(restore_runs(SECTION_ARRANGEMENT_RS, (CRATE / "src/section_arrangement.rs").read_text()))
    actual = actual[actual.index("use crate::exact") :]
    assert normalized(actual) == normalized(expected), "accounted arrangement derivation"


def verify_certificate_source():
    before = original("src/certificate.rs").decode()
    # Exact geometry restoration is checked by verify_adapter_context_source.
    after = (CRATE / "fixtures/adapter-context-reference/before-certificate.rs").read_text()
    owner_range_parent = "6c9fcb1cf5fa929d0f5d3fe32e8a98331af55235"
    owner_range_before = subprocess.check_output(["git", "-C", str(REPO), "show", f"{owner_range_parent}:crates/meridian-geometry/src/certificate.rs"], text=True)
    assert (CRATE / "fixtures/owner-range-reference/before-certificate.rs").read_text() == owner_range_before
    owner_range_start = after.index("// The caller already authenticated the owner set")
    owner_range_end = after.index("fn connected_link<const N: usize>", owner_range_start)
    after = after[:owner_range_start] + after[owner_range_end:]
    call = "    audit_original_owner_ranges(originals, &owners, b)?;"
    assert after.count(call) == 1
    after = after.replace(call, "    audit_original_components(originals, &owners, b)?;")
    owner_range_module = '\n#[cfg(test)]\n#[path = "owner_range_tests.rs"]\nmod owner_range_tests;\n'
    assert after.endswith(owner_range_module)
    after = after[:-len(owner_range_module)]
    assert after == owner_range_before, "non-owner-range source or 45 old tests changed"
    identity_parent = "dd7451091fdb3636768a3504caf91c9547f94fad"
    identity_before = subprocess.check_output(["git", "-C", str(REPO), "show", f"{identity_parent}:crates/meridian-geometry/src/certificate.rs"], text=True)
    assert (CRATE / "fixtures/identity-lifetime-reference/before-certificate.rs").read_text() == identity_before
    helper_start = after.index("// These records are part of the unchanged 40N+64")
    helper_end = after.index("/// Direct original-component adapter.", helper_start)
    after = after[:helper_start] + after[helper_end:]
    after = after.replace("    let mut input_members = Facet::input_memberships(originals, b)?;", "    let input_members = Facet::input_memberships(originals, b)?;")
    release = """    // Both authenticated identity sets have reached their last use. Their
    // original geometry/style records remain admitted for all later phases.
    input_members -= InputIdentityMaps { ids, owners }.release(b);
"""
    assert after.count(release) == 1
    after = after.replace(release, "")
    module = '\n#[cfg(test)]\n#[path = "identity_tests.rs"]\nmod identity_tests;\n'
    assert after.endswith(module)
    after = after[:-len(module)]
    assert after == identity_before, "non-identity source or 44 old tests changed"

    assert after.startswith('#[path = "sections.rs"]\nmod sections;\n\n')
    after = after.split("\n", 3)[3]
    begin = before.index("        let (barriers, coplanar) = b.with_retained(originals.len()")
    end = before.index("        drop(barriers);", begin)
    new_begin = after.index("        let (barriers, coplanar, sections) = b.with_retained(16,")
    new_end = after.index("        drop(barriers);", new_begin)
    restored = after[:new_begin] + before[begin:end] + after[new_end:]
    restored = restored.replace("    #[cfg(test)]\n    fn candidates(", "    fn candidates(")
    assert restored == before, "certificate outside section collection changed"
    return before


def rust_body(source, signature):
    start = source.index(signature)
    brace = source.index("{", start)
    depth = 0
    for i in range(brace, len(source)):
        if source[i] == "{": depth += 1
        elif source[i] == "}":
            depth -= 1
            if depth == 0: return source[start:i+1]
    raise AssertionError(signature)


def verify_section_collection(before):
    # Both paths retain the exact complete field and source-tie clauses.
    clause = before[before.index("    let mut winner = face.id();") :]
    clause = clause[:clause.index("\n}\n") + 2]
    current = restore_spatial("sections.rs", (CRATE / "src/sections.rs").read_text())
    start = current.index("    let mut winner = face.id();")
    assert normalized(current[start : current.index("\n}\n", start) + 2]) == normalized(clause)
    collection_parent = "9a9f13c9758ab3523f7dde5968daa4f957eacac1"
    old_sections = subprocess.check_output(["git", "-C", str(REPO), "show", f"{collection_parent}:crates/meridian-geometry/src/sections.rs"], text=True)
    assert (CRATE / "fixtures/section-collection-reference/before-sections.rs").read_text() == old_sections.split("#[cfg(test)]")[0].rstrip() + "\n"
    old_tests = old_sections.split("#[cfg(test)]\nmod tests", 1)[1]
    new_tests = current.split("#[cfg(test)]\nmod tests", 1)[1]
    assert new_tests.startswith(old_tests[:old_tests.rfind("}")]), "42 prior tests changed"
    for relative in ["src/section_tests.rs", "src/section_arrangement.rs"]:
        reference = subprocess.check_output(["git", "-C", str(REPO), "show", f"{collection_parent}:crates/meridian-geometry/{relative}"])
        if relative.endswith(SECTION_ARRANGEMENT_RS):
            assert normalized(strip_context(restore_runs(Path(relative).name, (CRATE / relative).read_text()))) == normalized(reference.decode())
        else:
            assert (CRATE / relative).read_bytes() == reference
    for signature in ["fn meets_outward_plane(", "fn outward_candidates(", "fn limiting_segment(", "pub(super) fn build(", "fn build_admitted(", "pub(super) fn occupied(", "pub(super) fn memberships(", "pub(super) fn fields_visible("]:
        assert rust_body(current, signature) == rust_body(old_sections, signature), signature


def verify():
    for verifier in (
        "verify_exact_leaf_tests_source.py",
        "verify_exact_leaf_source.py",
        "verify_vertex_dispatch_source.py",
        "verify_vertex_distances_source.py",
        "verify_section_control_source.py",
        "verify_separated_sections_source.py",
        "verify_cell_index_source.py",
        "verify_face_contact_source.py",
        "verify_convex_sections_source.py",
        "verify_source_work_refusal_source.py",
        "verify_source_work_source.py",
        "verify_interior_accounting_source.py",
        "verify_strict_interior_source.py",
        "verify_spatial_index_source.py",
        "verify_parity_index_source.py",
        "verify_proved_visits_source.py",
        "verify_incremental_run_source.py",
        "verify_live_runs_source.py",
        "verify_live_overlap_source.py",
        "verify_adapter_context_source.py",
    ):
        subprocess.run([sys.executable, "-B", str(CRATE / "tools" / verifier)], check=True)
    verify_context_snapshots()
    verify_frozen_fixtures()
    verify_shared_sources()
    verify_accounted_arrangement()
    before = verify_certificate_source()
    verify_section_collection(before)
    tests = sum(path.read_text().count("#[test]") for top in ["src", "tests"] for path in (CRATE / top).rglob("*.rs"))
    assert tests == 92, tests
    print(json.dumps({"status": "PASS_SOURCE_ONLY", "parent": PARENT, "currentRustTests": tests, "compilerOrGeometryExecuted": False}))


def missing_section_source(git, revisions):
    objects = subprocess.check_output(
        [*git, "cat-file", "--batch-check=%(objecttype)"],
        input="".join(f"{revision}^{{commit}}\n" for revision in revisions).encode("ascii"),
    ).decode("ascii").splitlines()
    return [revision for revision, kind in zip(revisions, objects, strict=True) if kind != "commit"]


def retain_section_commits(git, required):
    # A shallow boundary can leave otherwise related commits unreachable from
    # the archive tip. Retain every commit the original verifiers read.
    commands = "".join(
        f"update refs/meridian/geometry/source/{revision} {revision}\n"
        for revision in required
    )
    subprocess.run([*git, "update-ref", "--stdin"], input=commands.encode("ascii"), check=True)


def fetch_section_archive(git, revision, ref, depth, required):
    incoming = f"refs/meridian/geometry/incoming/{uuid4().hex}"
    fetch = [
        *git, "fetch", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", *depth,
    ]
    refspec = f"{ref}:{incoming}"

    def missing_parents():
        fetched = subprocess.check_output(
            [*git, "rev-parse", f"{incoming}^{{commit}}"], text=True,
        ).strip()
        if fetched != revision:
            raise ValueError(f"Historical geometry archive disagrees with its pinned commit: {ref}")
        return missing_section_source(git, required)

    try:
        origin = subprocess.run([*fetch, "origin", refspec], check=False)
        if origin.returncode or missing_parents():
            subprocess.run([*fetch, SECTION_UPSTREAM, refspec], check=True)
            if missing := missing_parents():
                raise ValueError(f"Missing original geometry source after fetching {ref}: {missing}")
        retain_section_commits(git, required)
    finally:
        subprocess.run([*git, "update-ref", "-d", incoming], check=True)


def prepare_historical_section_source():
    git = ["git", "-C", str(REPO)]
    shallow = subprocess.check_output([*git, "rev-parse", "--is-shallow-repository"], text=True).strip()
    # Both frozen refs have fewer than 192 commits to their roots. Fetching
    # this history also repairs repos that hold only the shallow archive tips.
    depth = ["--depth=192"] if shallow == "true" else []
    for revision, ref in SECTION_ARCHIVES:
        parents = SECTION_SOURCE_PARENTS if revision == SECTION_PARENT_REVISION else ()
        required = (revision, *parents)
        if missing_section_source(git, required):
            fetch_section_archive(git, revision, ref, depth, required)
        else:
            retain_section_commits(git, required)


def verify_checkout_fixture(git, archived, current, git_path):
    expected = archived.read_bytes()
    actual = current.read_bytes()
    if actual == expected:
        return
    # Existing Windows checkouts can contain Git's ordinary CRLF expansion.
    # Admit only that exact expansion, and only when Git maps it to the pinned blob.
    if b"\r" not in expected and actual == expected.replace(b"\n", b"\r\n"):
        actual_id = subprocess.check_output([*git, "hash-object", f"--path={git_path}", str(current)])
        expected_id = subprocess.check_output([*git, "hash-object", "--no-filters", str(archived)])
        if actual_id == expected_id:
            return
    raise ValueError(f"Historical section fixture bytes changed: {git_path}")


@contextmanager
def historical_section_checkout():
    revision = SECTION_REPLAY_REVISION
    crate_path = "crates/meridian-geometry"
    tree = "f1d806ed23fc4061086be3f1609942c0f4892de6"
    git = ["git", "-C", str(REPO)]
    required = (revision, SECTION_PARENT_REVISION, *SECTION_SOURCE_PARENTS)
    if missing_section_source(git, required):
        raise ValueError(
            "Missing pinned geometry source history. Run 'make geometry-source-history' "
            "or run this verifier with '--fetch-history' first."
        )
    archived_tree = subprocess.check_output(
        [*git, "rev-parse", f"{revision}:{crate_path}"], text=True
    ).strip()
    if archived_tree != tree:
        raise ValueError("Historical section crate tree disagrees with its pin")
    git_dir = subprocess.check_output(
        [*git, "rev-parse", "--path-format=absolute", "--git-common-dir"], text=True
    ).strip()
    with tempfile.TemporaryDirectory(prefix="meridian-historical-section-") as name:
        with subprocess.Popen(
            [*git, "-c", "core.autocrlf=false", "-c", "core.eol=lf", "archive", revision, crate_path],
            stdout=subprocess.PIPE,
        ) as archive:
            subprocess.run(["tar", "-xf", "-", "-C", name], stdin=archive.stdout, check=True)
            archive.stdout.close()
            if archive.wait() != 0:
                raise RuntimeError("Could not export the pinned historical section crate")
        archived = Path(name) / crate_path
        for fixture in (archived / "fixtures").rglob("*"):
            if fixture.is_file():
                relative = fixture.relative_to(archived)
                verify_checkout_fixture(git, fixture, CRATE / relative, f"{crate_path}/{relative.as_posix()}")
        env = dict(os.environ, GIT_DIR=git_dir)
        env.pop("GIT_WORK_TREE", None)
        env.pop("PYTHONOPTIMIZE", None)
        yield archived, env


def verify_historical_section_source():
    with historical_section_checkout() as (archived, env):
        print(f"Replaying the historical 92-test source checks at {SECTION_REPLAY_REVISION}.", flush=True)
        subprocess.run([sys.executable, "-B", str(archived / "tools" / Path(__file__).name)],
                       env=env, check=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["--fetch-history"]:
        prepare_historical_section_source()
    elif len(sys.argv) == 1:
        verify_historical_section_source()
    else:
        sys.exit(f"Usage: {Path(__file__).name} [--fetch-history]")
