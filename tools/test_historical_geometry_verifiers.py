"""Exercise maintained source verifiers with their authenticated historical inputs."""

from contextlib import redirect_stdout
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


TOOLS = Path(__file__).resolve().parents[1] / "crates/meridian-geometry/tools"
VERIFIERS = (
    "verify_cell_index_source",
    "verify_convex_sections_source",
    "verify_exact_leaf_source",
    "verify_section_source",
    "verify_separated_sections_source",
    "verify_source_work_source",
    "verify_strict_interior_source",
    "verify_vertex_distances_source",
)


def load_verifier(name):
    spec = importlib.util.spec_from_file_location(f"maintained_{name}", TOOLS / f"{name}.py")
    if spec is None or spec.loader is None:
        raise ValueError(f"Could not load source verifier {name}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class HistoricalGeometryVerifiers(unittest.TestCase):
    def test_geometry_fixture_accepts_only_git_checkout_line_endings(self):
        with patch.object(sys, "path", [str(TOOLS), *sys.path]):
            section = load_verifier("verify_section_source")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repository = root / "checkout"
            subprocess.run(["git", "init", "-q", str(repository)], check=True)
            command = ["git", "-C", str(repository), "-c", "core.autocrlf=true"]
            archived = root / "FROZEN.json"
            current = repository / archived.name
            archived.write_bytes(b'{\n  "files": {}\n}\n')
            pristine = archived.read_bytes()
            expanded = pristine.replace(b"\n", b"\r\n")
            current.write_bytes(expanded)
            section.verify_checkout_fixture(command, archived, current, current.name)
            for changed in (expanded.replace(b"files", b"other"), expanded.replace(b"\r\n", b"\n", 1)):
                with self.subTest(changed=changed), self.assertRaisesRegex(ValueError, "fixture bytes changed"):
                    current.write_bytes(changed)
                    section.verify_checkout_fixture(command, archived, current, current.name)
            current.write_bytes(expanded)
            (repository / ".gitattributes").write_text("FROZEN.json -text\n")
            with self.assertRaisesRegex(ValueError, "fixture bytes changed"):
                section.verify_checkout_fixture(command, archived, current, current.name)

    def test_preparation_repairs_shallow_archive_tips(self):
        selectors = set(subprocess.check_output(["git", "rev-parse", "--local-env-vars"], text=True).splitlines())
        isolated = {name: value for name, value in os.environ.items() if name not in selectors}
        with patch.dict(os.environ, isolated, clear=True), tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            original = root / "original"
            fork = root / "fork"

            def git(directory, *args):
                return subprocess.check_output(["git", "-C", str(directory), *args], text=True).strip()

            git(root, "init", "-q", "original")
            for message in ("parent", "first archive", "second archive"):
                git(original, "-c", "user.name=Geometry test", "-c", "user.email=geometry@example.test",
                    "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", message)
            parent = git(original, "rev-parse", "HEAD~2")
            first = git(original, "rev-parse", "HEAD~1")
            second = git(original, "rev-parse", "HEAD")
            git(original, "-c", "tag.gpgSign=false", "tag", "section", first)
            git(original, "-c", "tag.gpgSign=false", "tag", "source-parent", parent)
            git(original, "-c", "tag.gpgSign=false", "tag", "parents", second)
            git(root, "clone", "-q", "--bare", "--no-tags", original.as_uri(), str(fork))
            self.assertEqual(git(fork, "tag", "--list"), "")
            with patch.object(sys, "path", [str(TOOLS), *sys.path]):
                section = load_verifier("verify_section_source")
            archives = ((first, "refs/tags/section"), (second, "refs/tags/parents"))
            partial = root / "partial"
            git(root, "clone", "-q", "--bare", "--depth=1", "--no-tags", original.as_uri(), str(partial))
            git(partial, "-c", "tag.gpgSign=false", "tag", "parents", second)
            self.assertEqual(git(partial, "rev-parse", "--is-shallow-repository"), "true")

            for remote in (original, fork, partial):
                with self.subTest(origin=remote.name):
                    shallow = root / f"shallow-{remote.name}"
                    git(root, "clone", "-q", "--depth=1", "--no-tags", remote.as_uri(), str(shallow))
                    git(shallow, "fetch", "-q", "--depth=1", "--no-tags", original.as_uri(), "refs/tags/section")
                    fetch_head = shallow / ".git" / "FETCH_HEAD"
                    prior_fetch = fetch_head.read_bytes()
                    command = ["git", "-C", str(shallow)]
                    with patch.multiple(section, REPO=shallow, SECTION_ARCHIVES=archives,
                                        SECTION_UPSTREAM=original.as_uri(),
                                        SECTION_PARENT_REVISION=second, SECTION_SOURCE_PARENTS=(parent,)):
                        self.assertEqual(section.missing_section_source(command, (first, second, parent)), [parent])
                        if remote == partial:
                            git(shallow, "fetch", "-q", "--depth=192", "--no-write-fetch-head", "origin",
                                "refs/tags/parents:refs/probe")
                            self.assertEqual(git(shallow, "rev-parse", "refs/probe"), second)
                            self.assertEqual(section.missing_section_source(command, (parent,)), [parent])
                            git(shallow, "update-ref", "-d", "refs/probe")
                        section.prepare_historical_section_source()
                        self.assertEqual(fetch_head.read_bytes(), prior_fetch)
                        for revision, _ in archives:
                            retained = f"refs/meridian/geometry/source/{revision}"
                            self.assertEqual(git(shallow, "rev-parse", retained), revision)
                        self.assertEqual(git(shallow, "for-each-ref", "refs/meridian/geometry/incoming"), "")
                        git(shallow, "gc", "--prune=now")
                        self.assertEqual(section.missing_section_source(command, (first, second, parent)), [])

            disconnected = root / "disconnected-archives"
            git(root, "init", "-q", str(disconnected))
            git(disconnected, "remote", "add", "origin", original.as_uri())
            for tag in ("section", "parents", "source-parent"):
                git(disconnected, "fetch", "-q", "--depth=1", "--no-tags", "origin", f"refs/tags/{tag}")
            command = ["git", "-C", str(disconnected)]
            with patch.multiple(section, REPO=disconnected, SECTION_ARCHIVES=archives,
                                SECTION_PARENT_REVISION=second, SECTION_SOURCE_PARENTS=(parent,)):
                self.assertEqual(section.missing_section_source(command, (first, second, parent)), [])
                self.assertEqual(subprocess.run([*command, "merge-base", "--is-ancestor", parent, second]).returncode, 1)
                section.prepare_historical_section_source()
                self.assertEqual(git(disconnected, "rev-parse", f"refs/meridian/geometry/source/{parent}"), parent)
                git(disconnected, "gc", "--prune=now")
                self.assertEqual(section.missing_section_source(command, (first, second, parent)), [])

    def test_maintained_verifiers_replay_their_pinned_section_tree(self):
        self.assertTrue(__debug__, "Geometry source verification requires Python assertions.")
        with patch.object(sys, "path", [str(TOOLS), *sys.path]):
            section = load_verifier("verify_section_source")
            windows_checkout = {
                "GIT_CONFIG_COUNT": "2",
                "GIT_CONFIG_KEY_0": "core.autocrlf",
                "GIT_CONFIG_VALUE_0": "true",
                "GIT_CONFIG_KEY_1": "core.eol",
                "GIT_CONFIG_VALUE_1": "crlf",
            }
            with patch.dict(os.environ, windows_checkout), section.historical_section_checkout() as (
                archived, environment
            ), patch.dict(os.environ, environment, clear=True):
                for name in VERIFIERS:
                    with self.subTest(verifier=name):
                        module = load_verifier(name)
                        output = io.StringIO()
                        with patch.multiple(module, CRATE=archived, REPO=archived.parents[1]):
                            with redirect_stdout(output):
                                module.verify()
                        self.assertIn("PASS_SOURCE_ONLY", output.getvalue())
                adapter = load_verifier("verify_adapter_context_source")
                output = io.StringIO()
                with redirect_stdout(output):
                    adapter.verify(archived)
                self.assertIn("47 prior tests preserved", output.getvalue())
