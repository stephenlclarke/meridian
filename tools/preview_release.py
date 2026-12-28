"""Publish a qualified preview or stable release from its promotion branch."""
import argparse
from contextlib import contextmanager, nullcontext
import hashlib
import json
import os
import plistlib
import re
import shutil
import stat
import subprocess
import tempfile
import tomllib
import unicodedata
from pathlib import Path, PurePosixPath
from zipfile import BadZipFile, ZipFile
import preview12_policy

REPOSITORY = "stephenlclarke/meridian"
CODESIGN = "/usr/bin/codesign"
LIPO = "/usr/bin/lipo"
STAGING_ROOT = Path.home() / ".local/share/meridian-preview-releases"
STABLE_STAGING_ROOT = Path.home() / ".local/share/meridian-stable-releases"
PACKAGE_FILES = ("Meridian-macos-arm64.zip", "Meridian-windows-x64.zip", "RELEASE-NOTES.md")
TAG = re.compile(r"v(\d+)\.(\d+)\.(\d+)-preview\.([1-9]\d*)\Z")
STABLE_TAG = re.compile(r"v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\Z")
COMMIT = re.compile(r"([a-z]+)(?:\([^\n)]+\))?(!)?: ")
REQUIRED_CHECKS = {"Rust (macos-latest)",
                   "Documentation", "Coverage reports", "SonarQube (main)"}
PENDING_SAVE = re.compile(r"\.save-[0-9]+-[0-9a-f]{16}\.pending")
MAX_NOTICE_INVENTORY_BYTES = 10 * 1024**2
REQUIRED_RELEASE_CHECKS = {
    "Verify release source", "Windows Rust", "Windows Python",
    "Linux Rust and native coverage / Native renderer coverage", "Release platform coverage",
}
REUSED_RELEASE_CHECKS = {"Verify release source", "Reuse release platform coverage"}

WINDOWS_DEVICE_NAMES = {"CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"} | {
    prefix + digit for prefix in ("COM", "LPT") for digit in "123456789¹²³"
}


def run(executable, *args):
    if executable not in {"git", "gh", "/usr/bin/ditto", CODESIGN, LIPO}:
        raise ValueError("Only the fixed release tools may run")
    return subprocess.check_output([executable, *args], text=True).strip()


def source_commit(value):
    if not re.fullmatch(r"[0-9a-f]{40}", value):
        raise ValueError("Use an exact 40-character committed-main SHA")
    return bytes.fromhex(value).hex()


def api(path, *fields):
    return json.loads(run("gh", "api", path, *fields))


def previews(items):
    return sorted(
        (r for r in items if not r["draft"] and r["prerelease"] and TAG.fullmatch(r["tag_name"])),
        key=lambda r: (r["published_at"], r["id"]), reverse=True,
    )


def initial_tag(value):
    match = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", value)
    if not match:
        raise ValueError("Initial workspace version must be numeric SemVer")
    major, minor, patch = map(int, match.groups())
    return f"v{major}.{minor}.{patch}-preview.1"


def next_tag(previous, messages, initial):
    """Only a preview's tag is its version; never infer from a branch name."""
    if previous is None:
        return initial_tag(initial)
    match = TAG.fullmatch(previous)
    if not match:
        raise ValueError("Not a managed preview tag")
    major, minor, patch, serial = map(int, match.groups())
    bump = 0
    for message in messages:
        header = COMMIT.match(message.splitlines()[0])
        if (header and header[2]) or re.search(r"^BREAKING[ -]CHANGE: ", message, re.M):
            bump = max(bump, 3)
        elif header and header[1] == "feat":
            bump = max(bump, 2)
        elif header and header[1] in {"fix", "perf"}:
            bump = max(bump, 1)
    if bump == 3:
        major, minor, patch, serial = major + 1, 0, 0, 1
    elif bump == 2:
        minor, patch, serial = minor + 1, 0, 1
    elif bump == 1:
        patch, serial = patch + 1, 1
    else:
        serial += 1
    return f"v{major}.{minor}.{patch}-preview.{serial}"


def releases():
    pages = json.loads(run("gh", "api", "--paginate", "--slurp",
                           f"repos/{REPOSITORY}/releases?per_page=100"))
    return [release for page in pages for release in page]


def require_main_source(commit):
    comparison = api(f"repos/{REPOSITORY}/compare/{commit}...main")
    if comparison["status"] not in {"ahead", "identical"}:
        raise ValueError("Release source must be on remote main")


def plan(commit):
    require_main_source(commit)
    latest = previews(releases())
    previous = latest[0]["tag_name"] if latest else None
    revision = commit
    if previous:
        baseline = source_commit(api(f"repos/{REPOSITORY}/commits/{previous}")["sha"])
        run("git", "merge-base", "--is-ancestor", baseline, commit)
        if baseline == commit:
            raise ValueError("This source already has a published preview")
        revision = f"{baseline}..{commit}"
    messages = [m.strip() for m in run("git", "log", "--format=%B%x00", revision).split("\0") if m.strip()]
    cargo = tomllib.loads(run("git", "show", f"{commit}:Cargo.toml"))
    tag = next_tag(previous, messages, cargo["workspace"]["package"]["version"])
    return tag, [r["tag_name"] for r in latest[2:]]


def stable_release_state(commit, tag, *, recover=False):
    match = STABLE_TAG.fullmatch(tag or "")
    if not match:
        raise ValueError("Stable releases require an explicit vMAJOR.MINOR.PATCH tag")
    require_main_source(commit)
    published = [release for release in releases() if not release["draft"] and not release["prerelease"]]
    if recover:
        existing = next((release for release in published if release["tag_name"] == tag), None)
        if existing is not None:
            return existing
    version = tuple(map(int, match.groups()))
    for release in published:
        previous = STABLE_TAG.fullmatch(release["tag_name"])
        if previous and version <= tuple(map(int, previous.groups())):
            raise ValueError("Stable release version must increase")
    return None


def stable_plan(commit, tag):
    stable_release_state(commit, tag)
    return tag, []


def require_successful_attempt(latest, required_checks, error, alternatives=()):
    if not latest or latest["status"] != "completed" or latest["conclusion"] != "success":
        raise ValueError(error)
    route = f"repos/{REPOSITORY}/actions/runs/{latest['id']}/attempts"
    pending = [(set(required), {}) for required in (required_checks, *alternatives)]
    for attempt in range(latest["run_attempt"], 0, -1):
        jobs = api(f"{route}/{attempt}/jobs?per_page=100")["jobs"]
        if alternatives and any(
            job["name"] in required_checks and job["conclusion"] not in {"success", "skipped"}
            and any(job["name"] in remaining for remaining, _ in pending)
            for job in jobs
        ):
            raise ValueError(error)
        viable = []
        for remaining, completed in pending:
            selected = [job for job in jobs if job["name"] in remaining]
            successful = {job["name"] for job in selected if job["conclusion"] == "success"}
            if len(successful) != len(selected):
                continue
            # A partial rerun retains jobs that were not scheduled again.
            remaining.difference_update(successful)
            completed.update(dict.fromkeys(successful, attempt))
            if not remaining:
                return completed
            viable.append((remaining, completed))
        if not viable:
            break
        pending = viable
    raise ValueError(error)


def require_promotion_tip(commit, channel):
    if channel == "preview":
        branch = api(f"repos/{REPOSITORY}/branches/preview")
    elif channel == "stable":
        branch = api(f"repos/{REPOSITORY}/branches/stable")
    else:
        raise ValueError("Release branch must be preview or stable")
    if branch["commit"]["sha"] != commit:
        raise ValueError(f"Release source must be the current {channel} branch tip")


def verify_promotion(commit, channel):
    require_promotion_tip(commit, channel)
    route = f"repos/{REPOSITORY}/actions/workflows/release.yml/runs"
    branch = "stable" if channel == "stable" else "preview"
    page = api(f"{route}?branch={branch}&event=push&per_page=100")
    pushes = [
        run for run in page["workflow_runs"]
        if run["head_branch"] == channel and run["event"] == "push"
    ]
    # Reruns belong to their original push. They cannot supersede a later promotion event.
    latest = max(pushes, key=lambda run: (run["created_at"], run["id"]), default=None)
    error = f"The exact commit must pass release checks on {channel} before publication"
    if latest is None or latest["head_sha"] != commit:
        raise ValueError(error)
    completed = require_successful_attempt(
        latest, REQUIRED_RELEASE_CHECKS, error, alternatives=(REUSED_RELEASE_CHECKS,),
    )
    if completed.keys() == REUSED_RELEASE_CHECKS:
        verify_reused_release_evidence(latest["id"], completed["Reuse release platform coverage"], commit, channel)


def native_release_artifact(candidate):
    require_successful_attempt(candidate, REQUIRED_RELEASE_CHECKS, "Native release checks did not run")
    artifact_name = f"release-platform-coverage-{candidate['run_attempt']}"
    artifacts = api(f"repos/{REPOSITORY}/actions/runs/{candidate['id']}/artifacts?per_page=100")["artifacts"]
    for artifact in artifacts:
        if (artifact["name"] == artifact_name and not artifact["expired"]
                and type(artifact["id"]) is int and artifact["id"] > 0):
            return artifact["id"]
    return None


def reusable_release_evidence(commit, channel):
    """Find an immutable artifact from successful native checks on the other release branch."""
    other = {"preview": "stable", "stable": "preview"}[channel]
    route = f"repos/{REPOSITORY}/actions/workflows/release.yml/runs"
    response = api(f"{route}?branch={other}&head_sha={source_commit(commit)}&event=push&status=success&per_page=20")
    for candidate in response["workflow_runs"]:
        if candidate["head_sha"] != commit or candidate["head_branch"] != other or candidate["event"] != "push":
            continue
        try:
            artifact = native_release_artifact(candidate)
        except ValueError:
            continue
        if artifact is not None:
            return candidate["id"], artifact
    return None


def verify_reused_release_evidence(run_id, attempt, commit, channel):
    with tempfile.TemporaryDirectory(prefix="meridian-release-reuse-") as directory:
        run("gh", "run", "download", str(run_id), "--repo", REPOSITORY,
            "--name", f"release-native-reuse-{attempt}", "--dir", directory)
        receipt = Path(directory) / "native-reuse.json"
        if receipt.is_symlink() or not receipt.is_file() or receipt.stat().st_size > 4096:
            raise ValueError("Missing or invalid native release reuse receipt")
        data = preview12_policy._json(receipt.read_bytes())
    if (not isinstance(data, dict) or data.get("revision") != commit
            or any(type(data.get(key)) is not int or data[key] < 1 for key in ("run", "artifact"))):
        raise ValueError("Native release reuse receipt differs from the promoted commit")
    candidate = api(f"repos/{REPOSITORY}/actions/runs/{data['run']}")
    other = {"preview": "stable", "stable": "preview"}[channel]
    if (candidate["id"] != data["run"] or candidate["head_sha"] != commit
            or candidate["head_branch"] != other or candidate["event"] != "push"
            or candidate["path"] != ".github/workflows/release.yml"
            or native_release_artifact(candidate) != data["artifact"]):
        raise ValueError("The promotion no longer has the exact native release evidence it reused")


def package_files(identifier, channel="preview"):
    """Accept a package identifier, never agent-supplied filesystem paths."""
    if not identifier or not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", identifier):
        raise ValueError("Package identifier must contain only lowercase letters, digits and hyphens")
    staging = STABLE_STAGING_ROOT if channel == "stable" else STAGING_ROOT
    if staging.is_symlink():
        raise ValueError("Release staging root must not be a symlink")
    root = staging.resolve(strict=True)
    directory = root / identifier
    if directory.is_symlink() or directory.resolve(strict=True).parent != root:
        raise ValueError("Package directory must stay inside release staging")
    paths = [directory / name for name in (*PACKAGE_FILES, "release-receipt.json")]
    if any(p.is_symlink() or p.resolve().parent != directory for p in paths):
        raise ValueError("Package files must not be symlinks or escape release staging")
    if not all(p.is_file() for p in paths[:3]) or paths[3].exists():
        raise ValueError("Require both ZIPs, RELEASE-NOTES.md and a new receipt filename")
    return paths


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_macos(archive, *, require_arm64=False, source_notices=None, release_profile=None):
    if source_notices is not None or release_profile is not None:
        with ZipFile(archive) as bundle:
            reject_private_archive_members(bundle)
            verify_macos_archive_members(bundle)
    # ditto preserves the signed app's modes, symlinks and bundle metadata.
    with tempfile.TemporaryDirectory(prefix="meridian-release-signature-") as temporary:
        extraction = Path(temporary).resolve()
        run("/usr/bin/ditto", "-x", "-k", str(archive), str(extraction))
        apps = list(extraction.rglob("*.app"))
        if len(apps) != 1 or apps[0].resolve() != apps[0] or not apps[0].is_dir():
            raise ValueError("macOS archive must contain one .app bundle")
        app = apps[0]
        run(CODESIGN, "--verify", "--deep", "--strict", str(app))
        result = subprocess.run(
            [CODESIGN, "-dvv", str(app)], check=True,
            text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        if "Authority=Developer ID Application:" not in result.stderr:
            raise ValueError("macOS release requires a Developer ID Application signature")
        if release_profile is not None and f"TeamIdentifier={preview12_policy.TEAM}" not in result.stderr.splitlines():
            raise ValueError("macOS release must be signed by the Meridian Developer ID team")
        if require_arm64:
            verify_macos_arm64(app)
        if source_notices is not None:
            verify_macos_source_notices(app, *source_notices)
        if release_profile is not None:
            preview12_policy.verify_macos_notarization(app)
            verify_macos_launch_profile(app, release_profile)


def verify_macos_arm64(app):
    with (app / "Contents/Info.plist").open("rb") as stream:
        executable = plistlib.load(stream).get("CFBundleExecutable")
    if executable != "LaunchMeridian":
        raise ValueError("macOS release requires the separate LaunchMeridian bundle launcher")
    native = app / "Contents/MacOS"
    for name in (executable, "meridian-desktop"):
        binary = native / name
        if binary.is_symlink() or not binary.is_file() or not binary.resolve().is_relative_to(app.resolve()):
            raise ValueError(f"macOS bundle executable has an invalid path: {name}")
        if not os.access(binary, os.X_OK):
            raise ValueError(f"macOS bundle file is not executable: {name}")
        architectures = run(LIPO, "-archs", str(binary)).split()
        if "arm64" not in architectures:
            raise ValueError(f"macOS executable requires arm64: {name}")
        verify_macos_executable(binary, architectures)
    launcher = native / executable
    game = native / "meridian-desktop"
    if launcher.stat().st_size == game.stat().st_size and digest(launcher) == digest(game):
        raise ValueError("macOS release launcher duplicates the game executable")


def verify_macos_executable(binary, architectures):
    if len(architectures) == 1:
        with binary.open("rb") as stream:
            header = stream.read(32)
    else:
        with tempfile.TemporaryDirectory(prefix="meridian-release-architecture-") as directory:
            thin = Path(directory) / binary.name
            run(LIPO, str(binary), "-thin", "arm64", "-output", str(thin))
            with thin.open("rb") as stream:
                header = stream.read(32)
    try:
        preview12_policy._verify_macho_header(header, binary.name, {2})
    except ValueError as error:
        raise ValueError(f"macOS bundle member must be an arm64 Mach-O executable: {binary.name}") from error


def macos_release_profile(tag, commit):
    channel_folder = "Meridian Preview" if TAG.fullmatch(tag) else "Meridian Stable"
    return Path("Library/Application Support") / channel_folder / f"{tag}-{source_commit(commit)}" / "saves"


def verify_macos_launch_profile(app, relative_profile):
    # Run only the verified launcher. A native stub records what it would pass to the game.
    with tempfile.TemporaryDirectory(prefix="meridian-release-launcher-") as directory:
        root = Path(directory).resolve()
        contents = root / app.name / "Contents"
        native = contents / "MacOS"
        native.mkdir(parents=True)
        probe = native / "LaunchMeridian"
        game = native / "meridian-desktop"
        home = root / "profile"
        working_directory = root / "working"
        home.mkdir()
        working_directory.mkdir()
        shutil.copy2(app / "Contents/Info.plist", contents / "Info.plist")
        shutil.copy2(app / "Contents/MacOS/LaunchMeridian", probe)
        # A copied executable no longer has its Developer ID bundle. Sign the disposable copy.
        run(CODESIGN, "--remove-signature", str(probe))
        run(CODESIGN, "--force", "--sign", "-", str(probe))
        subprocess.run(["/usr/bin/clang", "-arch", "arm64", "-xc", "-", "-o", str(game)], check=True, input=b"""
            #include <stdio.h>
            int main(int argc, char **argv) {
                for (int i = 1; i < argc; i++) {
                    fputs(argv[i], stdout);
                    fputc(0, stdout);
                }
                return 0;
            }
        """)
        quoted = {name: json.dumps(str(path), ensure_ascii=False)
                  for name, path in (("root", root), ("probe", probe), ("game", game))}
        sandbox = f'''(version 1) (allow default)
            (deny file-write*) (deny network*) (deny process-fork)
            (deny file-read* (subpath "/Users") (subpath "/Volumes")
                             (subpath "/private/tmp") (subpath "/private/var/folders"))
            (allow file-read* (subpath {quoted['root']}))
            (deny process-exec)
            (allow process-exec (literal {quoted['probe']}) (literal {quoted['game']}))'''
        expected = b"--save-dir\0" + os.fsencode(home / relative_profile) + b"\0"
        try:
            result = subprocess.run(["/usr/bin/sandbox-exec", "-p", sandbox, str(probe)],
                                    cwd=working_directory, env={"HOME": str(home)}, capture_output=True,
                                    timeout=10, check=False)
        except (OSError, subprocess.TimeoutExpired) as error:
            raise ValueError(f"Could not run the isolated macOS launcher probe: {error}") from error
        if result.returncode:
            diagnostic = result.stderr[:400].decode(errors="replace").strip()
            raise ValueError(f"Isolated macOS launcher probe failed (exit {result.returncode}): {diagnostic!r}")
        if result.stdout != expected:
            raise ValueError(f"macOS launcher did not select the required release save directory: {relative_profile}")


def verify_downloads(tag, expected):
    with tempfile.TemporaryDirectory(prefix="meridian-release-download-") as temporary:
        run("gh", "release", "download", tag, "--repo", REPOSITORY, "--dir", temporary)
        for name, sha in expected.items():
            if name not in {*PACKAGE_FILES[:2], "SHA256SUMS.txt", "preview.json", "release.json"}:
                raise ValueError("Unexpected downloadable asset filename")
            if digest(Path(temporary) / name) != sha:
                raise ValueError(f"Downloaded asset differs: {name}")


def verify_checks(commit):
    route = f"repos/{REPOSITORY}/actions/workflows/ci.yml/runs"
    candidates = api(f"{route}?branch=main&head_sha={commit}&per_page=100")["workflow_runs"]
    matches = [
        run for run in candidates
        if run["head_sha"] == commit and run["head_branch"] == "main"
        and run["event"] in {"push", "workflow_dispatch"}
    ]
    latest = max(matches, key=lambda run: (run.get("run_started_at") or run["created_at"],
                                           run["id"], run["run_attempt"]), default=None)
    require_successful_attempt(latest, REQUIRED_CHECKS,
                               "Exact-main CI and Sonar must pass before publication")


def bounded_archive_members(bundle, platform):
    entries = bundle.infolist()
    if (len(entries) > preview12_policy.MAX_ENTRIES
            or sum(member.file_size for member in entries) > preview12_policy.MAX_EXPANDED_BYTES):
        raise ValueError(f"{platform} ZIP exceeds release archive limits")
    return entries


def verify_macos_archive_members(bundle):
    entries = bounded_archive_members(bundle, "macOS")
    members, folded, prefixes, sidecars = {}, set(), {}, {}
    for member in entries:
        name = member.filename
        if name != member.orig_filename or member.flag_bits & 1:
            raise ValueError(f"macOS ZIP contains a truncated or encrypted member: {name}")
        parts = preview12_policy._member_name(name)
        preview12_policy._record_zip_path(name, folded, prefixes)
        kind = preview12_policy._member_kind(name, member.external_attr >> 16, member.file_size)
        if kind == "symlink":
            raise ValueError(f"macOS ZIP contains an unsupported link: {name}")
        members[name] = {"kind": kind}
        if kind == "file" and (parts[0] == "__MACOSX" or parts[-1].startswith("._")):
            logical = parts[1:] if parts[0] == "__MACOSX" else parts
            if not logical or not logical[-1].startswith("._") or len(logical[-1]) < 3:
                raise ValueError(f"macOS ZIP contains unexpected AppleDouble data: {name}")
            payload = "/".join((*logical[:-1], logical[-1][2:]))
            key = unicodedata.normalize("NFC", payload).casefold()
            if key in sidecars:
                raise ValueError(f"macOS ZIP has more than one AppleDouble record for {payload}")
            sidecars[key] = payload
    preview12_policy._check_links(members, {})
    for key, payload in sidecars.items():
        if prefixes.get(key) != payload:
            raise ValueError(f"macOS ZIP AppleDouble record lacks an exact counterpart: {payload}")


def reject_private_archive_members(bundle):
    for member in bundle.infolist():
        if member.is_dir():
            continue
        parts = tuple(part.casefold().removeprefix("._") for part in PurePosixPath(member.orig_filename).parts)
        if not parts:
            raise ValueError("Empty filename in stable archive")
        name = parts[-1].rstrip(" .")
        if (name.endswith((".meridian", ".profraw")) or ".meridian." in name or PENDING_SAVE.fullmatch(name)
                or name in {"session.lock", "medusa-preview.lock"}
                or any(part == "saves" or part.startswith("saves-") for part in parts[:-1])):
            raise ValueError(f"Private save or session data in release archive: {member.filename}")


def required_macos_notice_sources(expected):
    required = {"Cargo.lock"}
    fleet = {}
    for destination, pin in expected.items():
        path = PurePosixPath(destination)
        source = pin["sourcePath"]
        if path.parts[0] != "Fleet provenance" or path.name == "LICENSE":
            required.add(source)
        if path.parts[0] == "Fleet provenance":
            fleet.setdefault(path.parent, {})[path.name] = source
    for hull, files in fleet.items():
        if "LICENSE" not in files:
            raise ValueError(f"Git fleet source inventory lacks a licence for {hull.name}")
        provenance = {source for name, source in files.items()
                      if name in {"MANIFEST.json", "SOURCE.json", "SOURCE-GEOMETRY.json", "TEXTURE-SOURCE.json"}
                      or name.endswith("-PROVENANCE.json")}
        if not provenance:
            provenance = {files[name] for name in ("resource.toml", "resource.toml.gz") if name in files}
        if not provenance:
            raise ValueError(f"Git fleet source inventory lacks provenance for {hull.name}")
        required.update(provenance)
    return required


def verify_macos_source_notices(app, commit, tree, expected):
    resources = app / "Contents/Resources"
    name = preview12_policy.SOURCE_NOTICE_INVENTORY_JSON
    path = resources / name
    if path.resolve() != path or not path.is_file():
        raise ValueError("macOS source notice inventory must be inside the signed app")
    if path.stat().st_size > MAX_NOTICE_INVENTORY_BYTES:
        raise ValueError("macOS source notice inventory exceeds the release size limit")
    inventory = preview12_policy._json(path.read_bytes())
    if (not isinstance(inventory, dict) or inventory.get("source") != commit
            or inventory.get("tree") != tree or not isinstance(inventory.get("files"), list)):
        raise ValueError("macOS source notice inventory differs from release source")
    required = required_macos_notice_sources(expected)
    seen = set()
    for notice in inventory["files"]:
        if not isinstance(notice, dict):
            raise ValueError("macOS source notice entry is invalid")
        source = notice.get("source")
        parts = preview12_policy._member_name(source)
        packaged = resources / "Notices" / Path(*parts)
        if (source in seen or notice.get("path") != packaged.relative_to(app.parent).as_posix()
                or packaged.resolve() != packaged or not packaged.is_file()):
            raise ValueError(f"macOS signed-app source notice has invalid location: {source}")
        seen.add(source)
        try:
            original = preview12_policy._git_bytes("cat-file", "blob", f"{commit}:{source}")
        except subprocess.CalledProcessError as error:
            raise ValueError(f"macOS source notice is absent from Git: {source}") from error
        sha = hashlib.sha256(original).hexdigest()
        if ((notice.get("bytes"), notice.get("sha256")) != (len(original), sha)
                or packaged.stat().st_size != len(original) or digest(packaged) != sha):
            raise ValueError(f"macOS signed-app source notice differs from Git: {source}")
    if not required <= seen:
        missing = ", ".join(sorted(required - seen))
        raise ValueError(f"macOS source notice inventory is incomplete: {missing}")

def check_notice_bytes(bundle, name, size, sha):
    try:
        entry = bundle.getinfo(name)
    except KeyError:
        raise ValueError(f"Missing stable source notice: {name}") from None
    if entry.is_dir() or entry.file_size != size or stat.S_ISLNK(entry.external_attr >> 16):
        raise ValueError(f"Stable source notice has invalid type or size: {name}")
    with bundle.open(entry) as data:
        if hashlib.file_digest(data, "sha256").hexdigest() != sha:
            raise ValueError(f"Stable source notice differs from Git: {name}")


def valid_windows_path_component(component):
    return (bool(component) and not component.endswith((".", " "))
            and not any(ord(character) < 32 or character in '<>:"\\|?*' for character in component)
            and component.split(".", 1)[0].rstrip(" ").upper() not in WINDOWS_DEVICE_NAMES)


def stable_windows_profile(script):
    # Match the full batch file and allow only an adjacent, isolated save directory.
    launcher = re.fullmatch(
        rb'@echo off\nsetlocal\npushd "%~dp0" \|\| exit /b 1\n'
        rb'"%~dp0bin\\meridian-desktop\.exe" --save-dir "%~dp0(saves-[a-z0-9]+(?:-[a-z0-9]+)*)"\n'
        rb'set "MERIDIAN_EXIT=%ERRORLEVEL%"\npopd\nexit /b %MERIDIAN_EXIT%\n',
        script.replace(b"\r\n", b"\n"),
    )
    if launcher is None or len(launcher[1]) > 255:
        raise ValueError("Windows launcher does not match the approved game command and save directory")
    return launcher[1].decode("ascii")


def verify_windows_archive(archive, commit, tree, expected):
    try:
        with ZipFile(archive) as bundle:
            entries = bounded_archive_members(bundle, "Windows")
            reject_private_archive_members(bundle)
            members = {}
            spellings = {}
            for member in entries:
                name = member.orig_filename.rstrip("/")
                parts = name.split("/")
                if (member.filename != member.orig_filename or member.flag_bits & 1
                        or "//" in member.orig_filename or not all(map(valid_windows_path_component, parts))
                        or stat.S_ISLNK(member.external_attr >> 16)):
                    raise ValueError(f"Windows archive has an unsafe member: {name}")
                if member.external_attr & 0x10 and not member.is_dir():
                    raise ValueError(f"Windows ZIP directory attribute does not match its member name: {name}")
                preview12_policy._member_kind(member.filename, member.external_attr >> 16, member.file_size)
                folded = name.casefold()
                if folded in members:
                    raise ValueError(f"Windows archive repeats a member: {name}")
                members[folded] = member
                path = PurePosixPath(name)
                for component in (path, *path.parents):
                    exact = str(component)
                    if spellings.setdefault(exact.casefold(), exact) != exact:
                        raise ValueError(f"Windows archive has conflicting path spellings: {name}")
            for member in members.values():
                for parent in PurePosixPath(member.filename).parents:
                    entry = members.get(str(parent).casefold())
                    if entry is not None and not entry.is_dir():
                        raise ValueError(f"Windows archive uses a file as a directory: {parent}")
            launcher_name = "Launch Meridian.cmd"
            launchers = [PurePosixPath(member.filename) for member in members.values()
                         if not member.is_dir() and PurePosixPath(member.filename).name.casefold() == launcher_name.casefold()]
            if (len(launchers) != 1 or launchers[0].name != launcher_name or len(launchers[0].parts) > 2):
                raise ValueError("Windows archive requires one top-level Launch Meridian.cmd with its exact spelling")
            root = launchers[0].parent
            executable = str(root / "bin/meridian-desktop.exe")
            inventory_name = str(root / "SOURCE-NOTICE-INVENTORY.json")
            required = [*map(str, launchers), executable, str(root / "README.txt"),
                        inventory_name]
            for name in required:
                member = members.get(name.casefold())
                if member is None or member.filename != name or member.file_size == 0:
                    raise ValueError(f"Windows archive missing required file: {name}")
            if members[inventory_name.casefold()].file_size > MAX_NOTICE_INVENTORY_BYTES:
                raise ValueError("Windows source notice inventory exceeds the release size limit")
            with bundle.open(str(launchers[0])) as script:
                profile = stable_windows_profile(script.read(4096))
                if script.read(1):
                    raise ValueError("Windows launcher has data after the approved command")
            save_root = str(root / profile).casefold()
            if (save_root in members and not members[save_root].is_dir()
                    or any(name.startswith(save_root + "/") for name in members)):
                raise ValueError("Windows archive must leave the launcher save directory empty")
            inventory = preview12_policy._json(bundle.read(inventory_name))
            preview12_policy.verify_source_notice_inventory(inventory, commit, tree, expected, "Windows release")
            for path, pin in expected.items():
                check_notice_bytes(bundle, str(root / "notices" / path), pin["bytes"], pin["sha256"])
            with bundle.open(executable) as binary:
                preview12_policy.verify_x64_pe(binary, executable, "Windows release",
                                               executable_size=bundle.getinfo(executable).file_size)
            corrupted = bundle.testzip()
            if corrupted is not None:
                raise ValueError(f"Windows archive failed ZIP integrity: {corrupted}")
    except (BadZipFile, EOFError, RuntimeError) as error:
        raise ValueError("Windows archive failed ZIP integrity") from error


def verify_build_receipts(archives, commit, tree, expected):
    directory = archives[0].parent
    for platform, archive in zip(("macos", "windows"), archives, strict=True):
        path = directory / f"{platform}-build.json"
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"Missing {platform} build receipt")
        data = json.loads(path.read_text())
        if data != {
            "schema": 1, "platform": platform, "source": commit, "tree": tree,
            "archiveSha256": expected[archive.name],
        }:
            raise ValueError(f"{platform} build receipt differs from the promoted source or archive")


def write_metadata(root, tag, commit, expected, notes):
    checksums = root / "SHA256SUMS.txt"
    metadata = root / ("preview.json" if TAG.fullmatch(tag) else "release.json")
    full_notes = root / "release-notes.md"
    with checksums.open("x") as stream:
        stream.writelines(f"{sha}  {name}\n" for name, sha in expected.items())
    with metadata.open("x") as stream:
        json.dump({"version": tag[1:], "source": commit, "assets": expected}, stream, indent=2)
    with full_notes.open("x") as stream:
        stream.write(notes)
        stream.write(f"\n\nVersion: `{tag}`. Source: `{commit}`.\n")
    return checksums, metadata, full_notes


def release_tag_ref(tag):
    expected = f"refs/tags/{tag}"
    refs = api(f"repos/{REPOSITORY}/git/matching-refs/tags/{tag}")
    return next((entry["object"] for entry in refs if entry["ref"] == expected), None)


def verify_release_tag(ref, tag, commit):
    if ref is None or ref["type"] != "tag":
        raise ValueError(f"An annotated tag is required for release {tag}")
    annotation = api(f"repos/{REPOSITORY}/git/tags/{source_commit(ref['sha'])}")
    target = annotation["object"]
    if annotation["tag"] != tag or target["type"] != "commit" or target["sha"] != commit:
        raise ValueError(f"Existing tag points to a different release source: {tag}")


def create_draft(tag, commit, archives, checksums, metadata, notes):
    # Ref creation is create-only. A verified matching tag can survive an interrupted upload.
    ref = release_tag_ref(tag)
    if ref is None:
        obj = api(f"repos/{REPOSITORY}/git/tags", "-f", f"tag={tag}",
                  "-f", f"message=Meridian {tag}\nSource: {commit}",
                  "-f", f"object={commit}", "-f", "type=commit")
        api(f"repos/{REPOSITORY}/git/refs", "-f", f"ref=refs/tags/{tag}",
            "-f", f"sha={source_commit(obj['sha'])}")
    else:
        verify_release_tag(ref, tag, commit)
    prerelease = ["--prerelease"] if TAG.fullmatch(tag) else []
    run("gh", "release", "create", tag, "--repo", REPOSITORY,
        "--verify-tag", "--draft", *prerelease, "--title", f"Meridian {tag}",
        "--notes-file", str(notes), *(str(p) for p in archives), str(checksums), str(metadata))


def release_for_tag(tag):
    return next((release for release in releases() if release["tag_name"] == tag), None)


def verify_existing_release(release, tag, commit, expected, notes, *, draft, allow_missing=False):
    if (release is None or release["tag_name"] != tag or release["draft"] != draft
            or release["prerelease"] != bool(TAG.fullmatch(tag))
            or (release.get("body") or "").rstrip("\n") != notes.read_text().rstrip("\n")):
        raise ValueError(f"Existing release does not match the prepared package: {tag}")
    assets = release["assets"]
    uploaded = {asset["name"]: asset.get("digest") for asset in assets if asset.get("state") == "uploaded"}
    expected_digests = {name: f"sha256:{sha}" for name, sha in expected.items()}
    resumable = draft and allow_missing
    starters = {asset["name"]: asset["id"] for asset in assets
                if resumable and asset.get("state") == "starter" and asset.get("size") == 0
                and not asset.get("digest")
                and type(asset.get("id")) is int and asset["id"] > 0}
    missing = expected.keys() - uploaded.keys()
    if (len(assets) != len(uploaded) + len(starters) or not starters.keys() <= missing
            or any(sum(asset.get("id") == asset_id for asset in assets) != 1 for asset_id in starters.values())
            or any(name not in expected_digests or expected_digests[name] != sha for name, sha in uploaded.items())
            or (missing and not resumable)):
        raise ValueError(f"Existing release has different assets: {tag}")
    verify_release_tag(release_tag_ref(tag), tag, commit)
    return missing, starters


def lock_publication_file(descriptor):
    if os.name == "nt":
        import msvcrt
        msvcrt.locking(descriptor, msvcrt.LK_NBLCK, 1)
    else:
        import fcntl
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)


@contextmanager
def stable_publication_lock():
    # Keep one lock file across processes. The OS releases the lock when the handle closes.
    if STABLE_STAGING_ROOT.is_symlink():
        raise ValueError("Release staging root must not be a symlink")
    lock = STABLE_STAGING_ROOT / ".publication-lock"
    if lock.is_symlink() or (lock.exists() and not lock.is_file()):
        raise ValueError("Stable publication lock must be a regular file")
    flags = os.O_RDWR | os.O_CREAT | getattr(os, "O_NOFOLLOW", 0)
    flags |= getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_BINARY", 0)
    with os.fdopen(os.open(lock, flags, 0o600), "r+b") as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise ValueError("Stable publication lock must be a regular file")
        try:
            lock_publication_file(stream.fileno())
        except OSError as error:
            raise ValueError("Another stable publication holds the staging lock") from error
        yield


def make_draft_public(tag, commit, channel, expected, notes):
    verify_promotion(commit, channel)
    if channel == "stable":
        stable_plan(commit, tag)
    verify_checks(commit)
    verify_existing_release(release_for_tag(tag), tag, commit, expected, notes, draft=True)
    require_promotion_tip(commit, channel)
    flags = ["--latest=true"] if channel == "stable" else ["--prerelease", "--latest=false"]
    run("gh", "release", "edit", tag, "--repo", REPOSITORY, "--draft=false", *flags)


def publish(args):
    commit = source_commit(args.commit)
    stable = args.channel == "stable"
    if not stable and args.tag:
        raise ValueError("Preview release tags are calculated from main history")
    if stable:
        tag, removal = args.tag, []
        published = stable_release_state(commit, tag, recover=not args.plan)
    else:
        tag, removal = plan(commit)
        published = None
    print(json.dumps({"tag": tag, "source": commit, "remove_after_verified_publication": removal}))
    if args.plan:
        return
    if published is None:
        verify_checks(commit)
        verify_promotion(commit, args.channel)
    with stable_publication_lock() if stable else nullcontext():
        files = package_files(args.package, args.channel)
        publish_package(commit, tag, args.channel, files, published=published)


def copy_package_input(source, destination):
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0)
    flags |= getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    invalid_input = f"Release package input must be a regular file: {source.name}"
    try:
        if not stat.S_ISREG(source.lstat().st_mode):
            raise ValueError(invalid_input)
        with os.fdopen(os.open(source, flags), "rb") as original:
            if not stat.S_ISREG(os.fstat(original.fileno()).st_mode):
                raise ValueError(invalid_input)
            with (destination / source.name).open("xb") as copy:
                shutil.copyfileobj(original, copy)
    except OSError as error:
        raise ValueError(f"Cannot snapshot release package input: {source.name}") from error
    return destination / source.name


def publish_package(commit, tag, channel, files, *, published=None):
    macos, windows, notes, receipt_path = files
    stable = channel == "stable"
    approval = None
    with tempfile.TemporaryDirectory(prefix="meridian-release-upload-") as temporary:
        staging = Path(temporary) / "package"
        staging.mkdir()
        archives = [copy_package_input(source, staging) for source in (macos, windows)]
        content = copy_package_input(notes, staging).read_text()
        if tag != preview12_policy.TAG:
            for platform in ("macos", "windows"):
                copy_package_input(macos.parent / f"{platform}-build.json", staging)
        if tag == preview12_policy.TAG:
            copy_package_input(macos.parent / preview12_policy.APPROVAL, staging)
            approval, approved_archives = preview12_policy.verify(*archives, commit, run)
        else:
            approved_archives = None
        expected = {path.name: digest(path) for path in archives}
        if tag != preview12_policy.TAG:
            tree = source_commit(run("git", "rev-parse", f"{commit}^{{tree}}"))
            verify_build_receipts(archives, commit, tree, expected)
            source = commit, tree, preview12_policy._expected_source_notices(commit, modern_release=True)
            verify_windows_archive(archives[1], *source)
            verify_macos(archives[0], require_arm64=True, source_notices=source,
                         release_profile=macos_release_profile(tag, commit))
        if approved_archives is not None and expected != approved_archives:
            raise ValueError("Preview 12 archive changed after independent approval")
        checksums, metadata, full_notes = write_metadata(Path(temporary), tag, commit, expected, content)
        expected.update({p.name: digest(p) for p in [checksums, metadata]})
        if published is not None:
            verify_existing_release(published, tag, commit, expected, full_notes, draft=False)
        else:
            verify_promotion(commit, channel)
            if stable:
                stable_plan(commit, tag)
            draft = release_for_tag(tag)
            if draft is None:
                create_draft(tag, commit, archives, checksums, metadata, full_notes)
            else:
                missing, starters = verify_existing_release(draft, tag, commit, expected, full_notes,
                                                            draft=True, allow_missing=True)
                if missing:
                    for asset_id in starters.values():
                        run("gh", "api", "--method", "DELETE", f"repos/{REPOSITORY}/releases/assets/{asset_id}")
                    assets = (str(path) for path in (*archives, checksums, metadata) if path.name in missing)
                    run("gh", "release", "upload", tag, "--repo", REPOSITORY, *assets)
                    verify_existing_release(release_for_tag(tag), tag, commit, expected, full_notes, draft=True)
            verify_downloads(tag, expected)
            make_draft_public(tag, commit, channel, expected, full_notes)
        verify_downloads(tag, expected)
        receipt = api(f"repos/{REPOSITORY}/releases/tags/{tag}")
        verify_existing_release(receipt, tag, commit, expected, full_notes, draft=False)
        write_receipt(receipt_path, receipt, expected, approval)
        if not stable:
            for old in previews(releases())[3:]:
                run("gh", "release", "delete", old["tag_name"], "--repo", REPOSITORY,
                    "--yes", "--cleanup-tag")
        print(receipt["html_url"])


def write_receipt(path, receipt, expected, approval):
    evidence = {"release": receipt, "verifiedDownloads": expected}
    if approval is not None:
        evidence["preview12ApprovalSHA256"] = approval
    # Install a complete receipt while preserving exclusive creation of the final name.
    with tempfile.TemporaryDirectory(prefix=".release-receipt-", dir=path.parent) as temporary:
        complete = Path(temporary) / path.name
        with complete.open("x") as stream:
            json.dump(evidence, stream, indent=2)
            stream.write("\n")
            stream.flush()
            os.fsync(stream.fileno())
        os.link(complete, path)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--channel", choices=("preview", "stable"), default="preview")
    parser.add_argument("--tag", help="Explicit version tag for a stable release")
    parser.add_argument("--package", help="Identifier of a prepared package inside release staging")
    parser.add_argument("--plan", action="store_true", help="Read-only version and retention plan")
    publish(parser.parse_args(argv))


if __name__ == "__main__":
    main()
