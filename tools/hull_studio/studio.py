"""Edit, validate and export Meridian ship definitions on this computer."""

import argparse
from contextlib import contextmanager, ExitStack
import json
import os
import stat
import subprocess
import sys
import tempfile
import threading
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit
from uuid import uuid4

from definitions import ROOT, encode, local_definition, parse, prepare, reference_bytes
from fit import fit_report
from showroom_bundle import showroom_executable
from surface import envelope_view


JAVASCRIPT_CONTENT_TYPE = "text/javascript; charset=utf-8"
API_EXPORT = "/api/export"

MAX_UPLOAD_BYTES = 64 * 1024 * 1024 + 32
WEB_FILES = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/index.html": ("index.html", "text/html; charset=utf-8"),
    "/style.css": ("style.css", "text/css; charset=utf-8"),
    "/app.js": ("app.js", JAVASCRIPT_CONTENT_TYPE),
    "/geometry.js": ("geometry.js", JAVASCRIPT_CONTENT_TYPE),
    "/viewer.js": ("viewer.js", JAVASCRIPT_CONTENT_TYPE),
}
CONTENT_SECURITY_POLICY = (
    "default-src 'self'; object-src 'none'; base-uri 'none'; "
    "frame-ancestors 'none'; form-action 'none'"
)


class InvalidHull(ValueError):
    def __init__(self, message, report=None, package=None):
        super().__init__(message)
        self.report = report
        self.package = package


def flight_export_definition(definition):
    if isinstance(definition, dict) and definition.get("schema") == 2:
        raise ValueError("Archived mesh inspection cannot be exported for flight")
    return definition


def build(definition, validator):
    package = prepare(definition)
    encoded = encode(package)
    operation = "inspect" if package.get("schema") == 2 else "validate"
    with tempfile.TemporaryDirectory(prefix="meridian-hull-") as folder:
        path = Path(folder) / "package.json"
        report_path = path.with_name("report.json")
        path.write_bytes(encoded)
        result = subprocess.run(
            [str(validator), operation, str(path), "--report", str(report_path)],
            capture_output=True,
            check=False,
        )
        report = parse(report_path.read_bytes()) if report_path.is_file() else {}
    if result.returncode not in (0, 1):
        raise RuntimeError(
            result.stderr.decode(errors="replace").strip() or "Could not run validator"
        )
    if not isinstance(report, dict):
        raise RuntimeError("The collision validator returned an invalid report")
    if result.returncode or report.get("valid") is not True:
        detail = (
            result.stderr.decode(errors="replace").strip() or "Hull validation failed"
        )
        raise InvalidHull(detail, report, package)
    return package, report


def inspect_surface(package, report):
    try:
        report["envelope"] = envelope_view(package)
        report["fit"] = fit_report(package, report["envelope"])
    except (ArithmeticError, ValueError) as error:
        report["viewWarning"] = str(error)
        report["supportPoints"] = [
            p for g in report.get("supportGroups", []) for p in g["points"]
        ]


class GamePreview:
    """Keep the disposable profile alive until its game process exits."""

    def __init__(self, executable):
        self.executable = executable
        self.lock = threading.Lock()
        self.running = False

    def launch(self, package):
        if self.executable is None:
            raise RuntimeError("The game inspector is unavailable in this installation")
        with self.lock:
            if self.running:
                raise RuntimeError(
                    "Close the open Showroom window before opening another ship"
                )
            workspace = tempfile.TemporaryDirectory(prefix="meridian-hull-showroom-")
            folder = Path(workspace.name)
            try:
                hull = folder / "ship.hull.json"
                hull.write_bytes(encode(package))
                profile = folder / "profile"
                profile.mkdir()
                child = subprocess.Popen(
                    [
                        str(self.executable),
                        "--save-dir",
                        str(profile),
                        "--inspect-hull-package",
                        str(hull),
                        "--open-authored-showroom",
                    ],
                    cwd=folder,
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.STDOUT,
                )
            except BaseException:
                workspace.cleanup()
                raise
            self.running = True

        startup = threading.Event()
        rendered = threading.Event()
        failure = []

        threading.Thread(
            target=self.monitor_game, args=(child, workspace, startup, rendered, failure), daemon=False,
        ).start()
        if not startup.wait(45):
            raise RuntimeError(
                "The game is still starting; its Showroom window has not confirmed a frame"
            )
        if not rendered.is_set():
            raise RuntimeError(
                f"Showroom did not open: {failure[0] if failure else 'game startup interrupted'}"
            )

    def monitor_game(self, child, workspace, startup, rendered, failure):
        last_line = ""
        try:
            with child.stdout as messages:
                for raw in messages:
                    line = raw.decode(errors="replace").strip()
                    if line == "MERIDIAN_HULL_STUDIO_READY":
                        rendered.set()
                        startup.set()
                    elif line:
                        last_line = line[-1000:]
            status = child.wait()
            if not rendered.is_set():
                failure.append(
                    last_line
                    or f"Game exited with status {status} before rendering"
                )
        finally:
            try:
                workspace.cleanup()
            finally:
                with self.lock:
                    self.running = False
                startup.set()

class StudioRequest(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        if sys.stderr is not None:
            super().log_message(fmt, *args)

    def respond(self, status, content, mime="application/json", attachment=False):
        self.send_response(status)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Security-Policy", CONTENT_SECURITY_POLICY)
        if attachment:
            self.send_header(
                "Content-Disposition", 'attachment; filename="ship.hull.json"'
            )
        self.end_headers()
        self.wfile.write(content)

    def local(self):
        address = f"127.0.0.1:{self.server.server_port}"
        return (
            self.headers.get("Host") == address
            and self.headers.get("Origin", f"http://{address}") == f"http://{address}"
        )

    def do_GET(self):
        if not self.local():
            return self.respond(403, encode({"error": "Use the local Studio address"}))
        route = urlsplit(self.path).path
        if route == "/api/capabilities":
            return self.respond(
                200, encode({"showroom": self.server.preview.executable is not None})
            )
        if route == "/api/example":
            return self.respond(200, self.server.example)
        resource = WEB_FILES.get(route)
        if resource is None:
            return self.respond(404, encode({"error": "Unknown resource"}))
        filename, mime = resource
        root = Path(__file__).with_name("web").resolve()
        path = (root / filename).resolve()
        if not path.is_relative_to(root) or not path.is_file():
            return self.respond(404, encode({"error": "Unknown resource"}))
        self.respond(200, path.read_bytes(), mime)

    def discard_locality_rejected_upload(self):
        # Winsock can reset a closed socket with unread request data,
        # discarding its 403 response. Drain bounded input without parsing it.
        try:
            remaining = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            remaining = 0
        if 0 < remaining <= MAX_UPLOAD_BYTES:
            while remaining:
                block = self.rfile.read(min(65536, remaining))
                if not block:
                    break
                remaining -= len(block)

    def quit_studio(self, body):
        if body != {}:
            raise ValueError("Expected an empty object")
        self.respond(200, encode({"closed": True}))
        threading.Thread(target=self.server.shutdown, daemon=True).start()


    def do_POST(self):
        if not self.local():
            self.discard_locality_rejected_upload()
            return self.respond(403, encode({"error": "Use the local Studio address"}))
        route = urlsplit(self.path).path
        if route not in ("/api/build", API_EXPORT, "/api/quit", "/api/showroom"):
            return self.respond(404, encode({"error": "Unknown operation"}))
        if self.headers.get_content_type() != "application/json":
            return self.respond(415, encode({"error": "Send a JSON definition"}))
        try:
            length = int(self.headers.get("Content-Length", "-1"))
            if not 0 < length <= MAX_UPLOAD_BYTES:
                return self.respond(
                    413, encode({"error": "Expected a JSON upload of at most 64 MiB"})
                )
            body = parse(self.rfile.read(length))
            if route == "/api/quit":
                self.quit_studio(body)
                return
            if not isinstance(body, dict) or set(body) != {"definition"}:
                raise ValueError("Expected an object with a definition field")
            definition = body["definition"]
            if route == API_EXPORT:
                flight_export_definition(definition)
            package, report = build(definition, self.server.validator)
            if route == "/api/showroom":
                self.server.preview.launch(package)
                return self.respond(200, encode({"opened": True}))
        except InvalidHull as error:
            if route == "/api/build" and error.report.get("supportGroups"):
                inspect_surface(error.package, error.report)
            return self.respond(
                422, encode({"error": str(error), "report": error.report})
            )
        except (ValueError, RecursionError, OverflowError) as error:
            return self.respond(422, encode({"error": str(error)}))
        except (OSError, RuntimeError) as error:
            return self.respond(503, encode({"error": str(error)}))
        return self.send_validated_package(route, package, report)

    def send_validated_package(self, route, package, report):
        if route == API_EXPORT:
            return self.respond(200, encode(package), attachment=True)
        inspect_surface(package, report)
        self.respond(200, encode({"package": package, "report": report}))


def export_destination(raw):
    requested = Path(raw)
    if not requested.name or ".." in requested.parts:
        raise argparse.ArgumentTypeError("Studio export requires a file path without parent traversal")
    try:
        if requested.is_absolute():
            # Recognise the macOS system alias without trusting TMPDIR.
            if sys.platform == "darwin" and (
                requested.is_relative_to("/var/folders") or requested.is_relative_to("/tmp")
            ):
                requested = Path("/private") / requested.relative_to("/")
            root = requested.parent
        else:
            root = Path.cwd()
        checked_path = root / requested
        destination = checked_path.resolve()
        if not destination.is_relative_to(root) or destination != checked_path:
            raise argparse.ArgumentTypeError("Studio export refuses symbolic links and directory redirects")
    except (RuntimeError, OSError) as error:
        raise argparse.ArgumentTypeError("Studio export requires an existing local output directory") from error
    if not destination.parent.is_dir() or (destination.exists() and not destination.is_file()):
        raise argparse.ArgumentTypeError("Studio export requires a file path in an existing directory")
    return requested


@contextmanager
def keep_windows_export_directory(parent):
    from ctypes import WinDLL, WinError, c_void_p
    from ctypes import wintypes

    kernel = WinDLL("kernel32", use_last_error=True)
    open_directory = kernel.CreateFileW
    open_directory.argtypes = (
        wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, c_void_p,
        wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE,
    )
    open_directory.restype = wintypes.HANDLE
    close = kernel.CloseHandle
    close.argtypes = (wintypes.HANDLE,)
    close.restype = wintypes.BOOL
    traverse = 0x20  # FILE_TRAVERSE participates in sharing checks without listing the directory.
    share_read_and_write = 3  # Allow publication while denying replacement of the directory itself.
    open_existing = 3
    directory_without_following_reparse = 0x02200000  # BACKUP_SEMANTICS | OPEN_REPARSE_POINT

    with ExitStack() as handles:
        for directory in (*reversed(parent.parents), parent):
            handle = open_directory(
                os.fspath(directory), traverse, share_read_and_write, None,
                open_existing, directory_without_following_reparse, None,
            )
            if handle == c_void_p(-1).value:
                raise WinError()
            handles.callback(close, handle)
            if directory.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                raise ValueError("Studio export refuses directory redirects")
        yield None


@contextmanager
def open_export_directory(parent):
    if os.name == "nt":
        with keep_windows_export_directory(parent.absolute()) as directory:
            yield directory
        return

    search = getattr(os, "O_SEARCH", getattr(os, "O_PATH", os.O_RDONLY))
    flags = search | os.O_DIRECTORY | os.O_NOFOLLOW
    descriptor = os.open(parent.anchor or ".", flags)
    try:
        components = parent.parts[1:] if parent.anchor else parent.parts
        for part in components:
            child = os.open(part, flags, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = child
        yield descriptor
    finally:
        os.close(descriptor)


def write_export(destination, directory, payload):
    temporary = f".meridian-{uuid4().hex}.tmp"
    target = destination.name
    if directory is None:
        temporary = destination.with_name(temporary)
        target = destination
    try:
        existing = os.stat(target, dir_fd=directory, follow_symlinks=False)
    except FileNotFoundError:
        pass
    else:
        if not stat.S_ISREG(existing.st_mode):
            raise ValueError("Studio export refuses to replace a symbolic link or non-file")
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0)
    descriptor = os.open(temporary, flags, mode=0o600, dir_fd=directory)
    try:
        with os.fdopen(descriptor, "wb") as stream:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary, target, src_dir_fd=directory, dst_dir_fd=directory)
    finally:
        try:
            os.unlink(temporary, dir_fd=directory)
        except FileNotFoundError:
            pass


def export_package(parser, sample, validator, destination):
    try:
        definition = flight_export_definition(parse(sample))
    except ValueError as error:
        parser.error(str(error))
    with open_export_directory(destination.parent) as directory:
        package, report = build(definition, validator)
        write_export(destination, directory, encode(package))
    print(json.dumps(report))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    binary = "meridian-hull-tool" + (".exe" if os.name == "nt" else "")
    default_validator = (
        Path(__file__).with_name(binary)
        if getattr(sys, "frozen", False)
        else ROOT / "target/release" / binary
    )
    parser.add_argument("--validator", type=Path, default=default_validator)
    parser.add_argument(
        "--game",
        type=Path,
        help="Meridian desktop executable for opening validated ships",
    )
    parser.add_argument(
        "--definition",
        type=Path,
        help="Open a local definition in place of Peregrine Mk III",
    )
    parser.add_argument(
        "--export", type=export_destination,
        help="Validate and export to a local file without opening the editor",
    )
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--no-browser", action="store_true")
    args = parser.parse_args()
    validator = args.validator.resolve()
    if not validator.is_file():
        parser.error(
            f"Build meridian-hull-tool or select it with --validator ({validator})"
        )
    sample = (
        encode(local_definition(args.definition))
        if args.definition
        else reference_bytes()
    )
    if args.export:
        export_package(parser, sample, validator, args.export)
        return
    with ThreadingHTTPServer(("127.0.0.1", args.port), StudioRequest) as server:
        game = (
            args.game.resolve()
            if args.game
            else showroom_executable(
                default_validator,
                Path(sys.executable),
                sys.platform,
                getattr(sys, "frozen", False),
            )
        )
        if args.game and not game.is_file():
            parser.error(f"Game executable is missing: {game}")
        server.preview = GamePreview(game if game.is_file() else None)
        server.validator, server.example = validator, sample
        address = f"http://127.0.0.1:{server.server_port}/"
        if sys.stdout is not None:
            print(f"Meridian Hull Studio is open at {address}", flush=True)
        if not args.no_browser:
            webbrowser.open(address)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError) as exc:
        sys.exit(str(exc))
