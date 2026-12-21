"""Authoring imports, measurements and the local validator boundary."""

from contextlib import chdir
import http.client
import io
import json
import os
import struct
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).parent / "hull_studio"))
import definitions
import fit
import studio


def sample():
    mesh = {"vertices": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "triangles": [[0, 1, 2]]}
    return {
        "id": "TEST-SKIF",
        "detail": dict(mesh),
        "native": dict(mesh),
        "metresPerUnit": 1,
        "roundingMetres": 0.01,
    }


class HullStudioTests(unittest.TestCase):
    def test_http_serves_only_the_shipped_editor_and_typed_json(self):
        with studio.ThreadingHTTPServer(
            ("127.0.0.1", 0), studio.StudioRequest
        ) as server:
            server.example = definitions.encode(sample())
            server.preview = studio.GamePreview(None)
            server.validator = Path("validator")
            worker = threading.Thread(target=server.serve_forever)
            worker.start()
            try:
                port = server.server_port
                address = f"127.0.0.1:{port}"

                def request(route, headers=None, method="GET", body=None):
                    connection = http.client.HTTPConnection(
                        "127.0.0.1", port, timeout=5
                    )
                    try:
                        connection.request(method, route, body=body, headers=headers or {})
                        response = connection.getresponse()
                        return response.status, dict(response.getheaders()), response.read()
                    finally:
                        connection.close()

                for route, (filename, mime) in studio.WEB_FILES.items():
                    with self.subTest(route=route):
                        status, headers, body = request(route)
                        self.assertEqual(status, 200)
                        self.assertEqual(headers["Content-Type"], mime)
                        self.assertEqual(
                            headers["Content-Security-Policy"], studio.CONTENT_SECURITY_POLICY
                        )
                        self.assertEqual(headers["X-Content-Type-Options"], "nosniff")
                        self.assertEqual(
                            body, (Path(studio.__file__).with_name("web") / filename).read_bytes()
                        )
                status, headers, body = request("/api/example")
                self.assertEqual(status, 200)
                self.assertEqual(headers["Content-Type"], "application/json")
                self.assertEqual(body, server.example)
                self.assertEqual(request("/geometry.test.mjs")[0], 404)
                self.assertEqual(request("/", {"Host": "invalid.local"})[0], 403)
                self.assertEqual(
                    request("/", {"Origin": "https://invalid.local", "Host": address})[0],
                    403,
                )
                package = sample() | {"name": "A < B & C"}
                report = {"valid": True}
                upload = definitions.encode({"definition": package})
                with mock.patch.object(studio, "build", return_value=(package, report)), mock.patch.object(studio, "inspect_surface"):
                    for route, expected in (
                        ("/api/build", {"package": package, "report": report}),
                        ("/api/export", package),
                    ):
                        status, headers, body = request(
                            route, {"Content-Type": "application/json"}, "POST", upload
                        )
                        self.assertEqual(status, 200)
                        self.assertEqual(headers["Content-Type"], "application/json")
                        self.assertEqual(headers["X-Content-Type-Options"], "nosniff")
                        self.assertEqual(headers["Content-Security-Policy"], studio.CONTENT_SECURITY_POLICY)
                        self.assertEqual(body, definitions.encode(expected))
            finally:
                server.shutdown()
                worker.join(5)

    def test_reference_keeps_exact_original_topology_and_appearance(self):
        src = definitions.ROOT / "assets/fleet/sh023"
        hull = definitions.parse(definitions.reference_bytes())
        self.assertEqual(hull["engineering"]["massKg"], 101208)
        self.assertEqual(
            [len(hull[k]["triangles"]) for k in ("detail", "native")], [3484, 512]
        )
        groups = bytes(hull["detail"]["groups"] + hull["native"]["groups"])
        self.assertEqual(groups, (src / "source-piece-membership.bin").read_bytes())
        self.assertEqual(len(set(groups)), 69)
        positions = b"".join(
            struct.pack("<3d", *p)
            for k in ("detail", "native")
            for p in hull[k]["vertices"]
        )
        self.assertEqual(positions, (src / "source.vertices").read_bytes()[16:])
        self.assertEqual(len(hull["faceTextures"]), 3484)
        self.assertEqual(len(hull["faceMaterials"]), 3484)
        self.assertIn("MIT License", hull["provenance"]["license"])
        self.assertEqual(len(hull["clearances"]), 4)
        self.assertLessEqual(fit.fit_report(hull, {})["maxMetres"], 1.133)

    def test_grouping_is_disjoint_unless_explicitly_shared(self):
        hull = sample()
        hull["detail"]["vertices"] += [[10, 0, 0], [10, 1, 0], [10, 0, 1]]
        hull["detail"]["triangles"] = [[0, 1, 2], [3, 4, 5]]
        result = definitions.prepare(hull)
        self.assertEqual(result["detail"]["groups"], [0, 0, 0, 1, 1, 1])
        self.assertTrue(
            set(result["native"]["groups"]).isdisjoint(result["detail"]["groups"])
        )
        self.assertNotIn("groups", hull["detail"])
        hull["native"]["groups"] = [7, 7, 7]
        hull["detail"]["groups"] = [7, 7, 7, 8, 8, 8]
        self.assertEqual(definitions.prepare(hull), hull)

    def test_invalid_input_and_external_path_refused(self):
        for raw in [b'{"id":1,"id":2}', b"[NaN]", b"[Infinity]"]:
            with self.assertRaises(ValueError):
                definitions.parse(raw)
        hull = sample()
        hull["detail"]["triangles"][0] = [0, 1, -1]
        with self.assertRaisesRegex(ValueError, "invalid triangle"):
            definitions.prepare(hull)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            p = root / "hull.json"
            (root / "detail.json").write_bytes(b'{"vertices":[]}')
            p.write_text('{"detail":{"file":"detail.json"}}')
            self.assertEqual(
                definitions.local_definition(p)["detail"], {"vertices": []}
            )
            p.write_text('{"detail":{"file":"../other.json"}}')
            with self.assertRaisesRegex(ValueError, "directory"):
                definitions.local_definition(p)

    def test_cli_export_accepts_explicit_user_selected_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "source.json"
            destination = root / "selected" / "result.json"
            destination.parent.mkdir()
            validator = root / "validator"
            validator.touch()
            definition = sample()
            source.write_bytes(definitions.encode(definition))
            package = definitions.prepare(definition)
            args = [
                "studio.py", "--validator", os.fspath(validator), "--definition",
                os.fspath(source), "--export", os.fspath(destination),
            ]
            with (
                mock.patch.object(sys, "argv", args),
                mock.patch.object(studio, "build", return_value=(package, {"valid": True})) as build,
                mock.patch("builtins.print"),
            ):
                studio.main()
                self.assertEqual(destination.read_bytes(), definitions.encode(package))
                destination.write_bytes(b"previous export")
                studio.main()
            self.assertEqual(build.call_args_list, [mock.call(definition, validator.resolve())] * 2)
            self.assertEqual(destination.read_bytes(), definitions.encode(package))
            self.assertEqual(list(destination.parent.iterdir()), [destination])

    @unittest.skipUnless(sys.platform == "darwin", "Requires the macOS system alias")
    def test_cli_export_accepts_the_mac_system_tmp_alias(self):
        with tempfile.TemporaryDirectory(dir="/private/tmp") as tmp:
            explicit = Path(tmp) / "result.json"
            alias = Path("/tmp") / explicit.relative_to("/private/tmp")
            self.assertEqual(studio.export_destination(alias), explicit)

    def test_cli_export_refuses_parent_traversal_and_non_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            for requested in ("../keep.json", root, root / "absent" / "new.json"):
                with self.subTest(requested=requested):
                    with self.assertRaises(studio.argparse.ArgumentTypeError):
                        studio.export_destination(requested)
            self.assertEqual(list(root.iterdir()), [])

    @unittest.skipUnless(os.name == "nt", "Requires Windows file names")
    def test_cli_export_refuses_reserved_windows_names(self):
        for requested in ("NUL.json", "ship.json:stream", r"ambiguous.\ship.json", r"ambiguous \ship.json"):
            with self.subTest(requested=requested):
                with self.assertRaisesRegex(studio.argparse.ArgumentTypeError, "ordinary Windows filename"):
                    studio.export_destination(requested)

    @unittest.skipUnless(os.name == "nt", "Requires Windows drive syntax")
    def test_cli_export_refuses_partial_windows_root_names(self):
        for requested in (r"\selected\ship.json", r"C:selected\ship.json"):
            with self.subTest(requested=requested):
                with self.assertRaisesRegex(studio.argparse.ArgumentTypeError, "full Windows drive path"):
                    studio.export_destination(requested)

    @unittest.skipUnless(os.name == "nt", "Requires Windows filename comparison")
    def test_cli_replaces_a_windows_export_using_native_case_equivalence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            result = root / "Ship.json"
            result.write_bytes(b"previous export")
            requested = root / "SHIP.json"
            if not requested.is_file():
                self.skipTest("The volume distinguishes these filename spellings")
            with studio.open_export_directory(requested.parent) as directory:
                studio.write_export(requested, directory, b"new export")
            self.assertEqual(result.read_bytes(), b"new export")
            self.assertEqual([file.name for file in root.iterdir()], [result.name])

    @unittest.skipUnless(os.name == "nt", "Requires Windows filename comparison")
    def test_cli_refuses_when_the_windows_handle_names_a_different_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            selected = root / "chosen.obj"
            other = root / "other.obj"
            selected.write_bytes(b"chosen export")
            other.write_bytes(b"different export")
            reported_name = r"\other.obj"

            def report_name(_handle, buffer, _size, _flags):
                if buffer is None:
                    return len(reported_name) + 1
                buffer.value = reported_name
                return len(reported_name)

            with studio.open_export_directory(root) as directory:
                with mock.patch("windows_export.get_final_path", side_effect=report_name):
                    with self.assertRaisesRegex(ValueError, "existing export file's full name"):
                        studio.write_export(selected, directory, b"new export")
            self.assertEqual(selected.read_bytes(), b"chosen export")
            self.assertEqual(other.read_bytes(), b"different export")
            self.assertEqual(set(root.iterdir()), {selected, other})

    @unittest.skipUnless(os.name == "nt", "Requires Windows short filenames")
    def test_cli_refuses_to_replace_existing_exports_through_a_windows_short_name(self):
        import ctypes
        from ctypes import wintypes

        short_path = ctypes.WinDLL("kernel32", use_last_error=True).GetShortPathNameW
        short_path.argtypes = (wintypes.LPCWSTR, wintypes.LPWSTR, wintypes.DWORD)
        short_path.restype = wintypes.DWORD
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            result = root / "Selected hull export with a long name.json"
            result.write_bytes(b"previous export")
            size = short_path(os.fspath(result), None, 0)
            if not size:
                raise ctypes.WinError(ctypes.get_last_error())
            buffer = ctypes.create_unicode_buffer(size)
            if not short_path(os.fspath(result), buffer, size):
                raise ctypes.WinError(ctypes.get_last_error())
            alias = Path(buffer.value)
            if alias.name == result.name:
                self.skipTest("The volume does not generate short names")
            checked = studio.export_destination(alias)
            with studio.open_export_directory(checked.parent) as directory:
                with self.assertRaisesRegex(ValueError, "existing export file's full name"):
                    studio.write_export(checked, directory, b"new export")
            self.assertEqual(alias.read_bytes(), b"previous export")
            self.assertEqual(result.read_bytes(), b"previous export")
            self.assertEqual(list(root.iterdir()), [result])

    def test_cli_export_refuses_links(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            target = root / "keep.json"
            target.write_bytes(b"existing")
            output = root / "output"
            output.mkdir()
            link = root / "linked.json"
            redirected = root / "redirected"
            try:
                link.symlink_to(target)
                redirected.symlink_to(output, target_is_directory=True)
            except OSError as error:
                if os.name != "nt" or getattr(error, "winerror", None) != 1314:
                    raise
                self.skipTest("Windows does not grant symbolic link creation to this account")
            for requested in (link, redirected / "new.json"):
                with self.subTest(requested=requested):
                    with self.assertRaises(studio.argparse.ArgumentTypeError):
                        studio.export_destination(requested)
            with mock.patch.object(studio.tempfile, "gettempdir", return_value=os.fspath(redirected)):
                with self.assertRaises(studio.argparse.ArgumentTypeError):
                    studio.export_destination(redirected / "new.json")
            self.assertEqual(target.read_bytes(), b"existing")
            self.assertEqual(list(output.iterdir()), [])

    def test_cli_export_writes_only_to_the_opened_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            output = root / "output"
            output.mkdir()
            moved = root / "moved"
            result = output / "result.json"
            package = definitions.prepare(sample())

            def build_during_move(*_):
                if os.name == "nt":
                    with self.assertRaises(PermissionError):
                        output.rename(moved)
                else:
                    output.rename(moved)
                    output.mkdir()
                return package, {"valid": True}

            with mock.patch.object(studio, "build", side_effect=build_during_move), mock.patch("builtins.print"):
                studio.export_package(None, definitions.encode(sample()), root / "validator", result)
            published = result if os.name == "nt" else moved / result.name
            self.assertEqual(published.read_bytes(), definitions.encode(package))
            self.assertEqual(list(published.parent.iterdir()), [published])
            if os.name != "nt":
                self.assertEqual(list(output.iterdir()), [])

    def test_cli_export_preserves_the_previous_file_when_atomic_replace_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            result = root / "result.json"
            result.write_bytes(b"previous export")
            replace = "windows_export.rename_file" if os.name == "nt" else "os.replace"
            with studio.open_export_directory(root) as directory:
                with mock.patch(replace, side_effect=OSError("Publication refused")):
                    with self.assertRaisesRegex(OSError, "Publication refused"):
                        studio.write_export(result, directory, b"new export")
            self.assertEqual(result.read_bytes(), b"previous export")
            self.assertEqual(list(root.iterdir()), [result])

    @unittest.skipIf(os.name == "nt", "Windows holds the working directory open")
    def test_relative_export_uses_the_working_directory_after_it_moves(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            working = root / "working"
            working.mkdir()
            moved = root / "moved"
            package = definitions.prepare(sample())

            with chdir(working):
                result = studio.export_destination("result.json")
                working.rename(moved)
                working.mkdir()
                with mock.patch.object(studio, "build", return_value=(package, {})), mock.patch("builtins.print"):
                    studio.export_package(None, definitions.encode(sample()), root / "validator", result)

            self.assertEqual((moved / "result.json").read_bytes(), definitions.encode(package))
            self.assertEqual(list(working.iterdir()), [])

    @unittest.skipUnless(hasattr(os, "O_SEARCH") or hasattr(os, "O_PATH"), "Requires search-only directory access")
    def test_cli_export_works_beneath_a_search_only_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            parent = Path(tmp).resolve() / "search-only"
            output = parent / "output"
            output.mkdir(parents=True)
            result = output / "result.json"
            parent.chmod(0o100)
            try:
                with studio.open_export_directory(output) as directory:
                    studio.write_export(result, directory, b"package")
            finally:
                parent.chmod(0o700)
            self.assertEqual(result.read_bytes(), b"package")

    def test_nearest_sample_uses_face_interiors_and_respects_scale(self):
        face = [[0, 0, 0], [4, 0, 0], [0, 4, 0]]
        for query, expected in [
            ([1, 1, 1], [1, 1, 0]),
            ([5, 0, 1], [4, 0, 0]),
            ([2, 3, 1], [1.5, 2.5, 0]),
        ]:
            self.assertEqual(list(fit.closest(query, face)), expected)
        package = definitions.prepare(sample())
        package["metresPerUnit"] = 4
        envelope = {
            "vertices": [[1, 1, 1], [1, 2, 1], [2, 1, 1]],
            "triangles": [[0, 1, 2]],
        }
        measured = fit.fit_report(package, envelope)
        self.assertEqual(measured["maxMetres"], 1)
        self.assertEqual(measured["nearestPoint"][2], 0)

    def test_archived_mesh_uses_inspect_and_refuses_flight_export(self):
        archive = sample() | {"schema": 2}
        with self.assertRaisesRegex(ValueError, "cannot be exported for flight"):
            studio.flight_export_definition(archive)
        ordinary = sample() | {"schema": 1}
        self.assertIs(studio.flight_export_definition(ordinary), ordinary)

        def validate(args, **kwargs):
            self.assertEqual(args[1], "inspect")
            self.assertEqual(definitions.parse(Path(args[2]).read_bytes())["schema"], 2)
            Path(args[4]).write_bytes(b'{"valid":true}')
            return mock.Mock(returncode=0)

        with mock.patch.object(studio.subprocess, "run", side_effect=validate):
            _, report = studio.build(archive, Path("/example/meridian-hull-tool"))
        self.assertEqual(report, {"valid": True})

    def test_game_preview_uses_a_private_profile_and_the_exact_package(self):
        preview = studio.GamePreview(Path("/example/meridian-desktop"))
        finished, cleaned = threading.Event(), threading.Event()
        child = mock.Mock()
        child.stdout = io.BytesIO(b"MERIDIAN_HULL_STUDIO_READY\n")
        child.wait.side_effect = finished.wait
        original = tempfile.TemporaryDirectory

        def workspace(*args, **kwargs):
            folder = original(*args, **kwargs)
            cleanup = folder.cleanup

            def close():
                cleanup()
                cleaned.set()

            folder.cleanup = close
            return folder

        with mock.patch.object(
            studio.subprocess, "Popen", return_value=child
        ) as launch:
            with mock.patch.object(
                studio.tempfile, "TemporaryDirectory", side_effect=workspace
            ):
                preview.launch({"id": "CONFIG-ONLY"})
            try:
                argv = launch.call_args.args[0]
                profile = Path(argv[argv.index("--save-dir") + 1])
                authored = Path(argv[argv.index("--inspect-hull-package") + 1])
                self.assertEqual(authored.parent, profile.parent)
                self.assertEqual(
                    json.loads(authored.read_bytes()), {"id": "CONFIG-ONLY"}
                )
                self.assertEqual(list(profile.iterdir()), [])
                self.assertIn("--open-authored-showroom", argv)
                with self.assertRaisesRegex(RuntimeError, "Close the open Showroom"):
                    preview.launch({"id": "OTHER"})
            finally:
                finished.set()
            self.assertTrue(cleaned.wait(2))
            self.assertFalse(profile.parent.exists())

    def test_game_launch_failure_frees_the_private_workspace(self):
        preview = studio.GamePreview(Path("/missing/desktop"))
        with mock.patch.object(
            studio.subprocess, "Popen", side_effect=OSError("missing")
        ) as launch:
            with self.assertRaisesRegex(OSError, "missing"):
                preview.launch({})
            self.assertFalse(launch.call_args.kwargs["cwd"].exists())
            self.assertFalse(preview.running)
        with self.assertRaisesRegex(RuntimeError, "unavailable"):
            studio.GamePreview(None).launch({})

    def test_process_start_without_a_rendered_frame_reports_the_actual_error(self):
        preview = studio.GamePreview(Path("/example/meridian-desktop"))
        child = mock.Mock(stdout=io.BytesIO(b"Graphics adapter unavailable\n"))
        child.wait.return_value = 1
        with mock.patch.object(studio.subprocess, "Popen", return_value=child):
            with self.assertRaisesRegex(RuntimeError, "Graphics adapter unavailable"):
                preview.launch({"id": "TEST"})
        self.assertFalse(preview.running)

    def test_validation_failure_never_exports(self):
        def reject(argv, **kwargs):
            self.assertEqual(argv[1], "validate")
            self.assertEqual(json.loads(Path(argv[2]).read_bytes())["id"], "TEST-SKIF")
            report = {"valid": False, "diagnostics": [{"message": "Blocked bow"}]}
            Path(argv[-1]).write_bytes(definitions.encode(report))
            return studio.subprocess.CompletedProcess(argv, 1, b"", b"Blocked bow")

        with mock.patch.object(studio.subprocess, "run", side_effect=reject):
            with self.assertRaisesRegex(studio.InvalidHull, "Blocked bow") as context:
                studio.build(sample(), Path("validator"))
            self.assertFalse(context.exception.report["valid"])


if __name__ == "__main__":
    unittest.main()
