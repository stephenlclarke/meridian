#!/usr/bin/env bash
set -euo pipefail

python=${PYTHON:-python3}
mode=${1:-check}
reports=(coverage/lcov.info coverage/clippy.json coverage/python-sonar.xml
         coverage/hull-studio.lcov coverage/branding-sonar.xml)
revision_file=coverage/dev-macos-revision
manifest=coverage/dev-macos.sha256
archive=target/meridian-dev/Meridian-Dev-Coverage.zip
work=
snapshot=
root=$(pwd -P)
commit=$(git rev-parse HEAD)

if ! cmp -s "${BASH_SOURCE[0]}" <(git show "$commit:.github/scripts/macos_quality.sh"); then
  printf '%s\n' 'The Mac quality harness must match the committed script.' >&2
  exit 1
fi

validate_paths() {
  "$python" -B - "$root" "$@" <<'PYTHON'
from pathlib import Path
import sys

sys.path.insert(0, str(Path.cwd() / ".github/scripts"))
from coverage_workspace import workspace_path

root = Path(sys.argv[1])
for path in sys.argv[2:]:
    workspace_path(path, root)
PYTHON
}

validate_paths coverage "$revision_file" "$manifest" "${reports[@]}"
if [[ "$mode" == check ]]; then
  validate_paths "$archive"
fi
mkdir -p coverage
lock="$root/coverage/.dev-macos.lock"
if [[ -L "$lock" ]] || ! exec 9>> "$lock" || ! /usr/bin/lockf -s -t 0 9; then
  printf '%s\n' 'Another local Mac check or Sonar scan is using the coverage reports in this checkout.' >&2
  exit 1
fi
cleanup() {
  if [[ -n "$snapshot" ]]; then
    cd "$root"
    git worktree remove --force "$snapshot"
  fi
  if [[ -n "$work" ]]; then
    rm -rf "$work"
  fi
}
trap cleanup EXIT

prepare_snapshot() {
  local commit=$1
  python=$("$python" -c 'import os, sys; print(os.path.abspath(sys.executable))')
  work=$(mktemp -d "$root/coverage/dev-macos.XXXXXXXX")
  git worktree add --detach "$work/source" "$commit"
  snapshot="$work/source"
  cd "$snapshot"
  mkdir -p coverage
}

# Preserve measured results while moving absolute source paths between checkouts.
rebind_reports() {
  "$python" -B - "$1" "$2" "$3" "${reports[@]}" <<'PYTHON'
import json
import os
from pathlib import Path
import sys
import tempfile
from xml.sax.saxutils import escape

sys.path.insert(0, str(Path.cwd() / ".github/scripts"))
from coverage_workspace import workspace_path

source, destination, storage = map(Path, sys.argv[1:4])
for relative in sys.argv[4:]:
    output = workspace_path(relative, storage)
    path = Path(relative)
    result = path.read_text(encoding="utf-8")
    if not result:
        sys.exit(f"Missing coverage measurements in {path}")
    before, after = str(source), str(destination)
    if path.suffix == ".json":
        before, after = (json.dumps(value)[1:-1] for value in (before, after))
    elif path.suffix == ".xml":
        before, after = (escape(value) for value in (before, after))
    with tempfile.TemporaryDirectory(prefix=".report-", dir=output.parent) as temporary:
        report = Path(temporary) / output.name
        report.write_text(result.replace(before, after), encoding="utf-8")
        os.replace(report, output)
PYTHON
}

case "$mode" in
  sonar)
    revision=$commit
    if [[ "$(git symbolic-ref -q HEAD)" != refs/heads/main || -n "$(git status --porcelain --untracked-files=all)" ]]; then
      printf '%s\n' 'Sonar publication requires a clean checkout of main.' >&2
      exit 1
    fi
    remote=$(gh api --hostname github.com repos/stephenlclarke/meridian/git/ref/heads/main --jq .object.sha)
    if [[ "$remote" != "$revision" ]]; then
      printf '%s\n' 'Local main must match stephenlclarke/meridian main on GitHub.' >&2
      exit 1
    fi
    if [[ ! -f "$revision_file" || ! -f "$manifest" ]]; then
      printf '%s\n' 'Run make dev-macos-check on this commit before publishing its coverage.' >&2
      exit 1
    fi
    prepare_snapshot "$revision"
    cp "$root/$revision_file" "$root/$manifest" coverage/
    for report in "${reports[@]}"; do
      cp "$root/$report" "$report"
    done
    if ! cmp -s "$revision_file" <(printf '%s\n' "$revision" "$root") ||
        ! cmp -s "$manifest" <(/usr/bin/shasum -a 256 "${reports[@]}" "$revision_file"); then
      printf '%s\n' 'Run make dev-macos-check on this commit in this checkout before publishing its coverage.' >&2
      exit 1
    fi
    rebind_reports "$root" "$snapshot" "$snapshot"
    "$python" -B .github/scripts/verify_sonar_policy.py
    sonar-scanner "-Dsonar.projectVersion=$revision" "-Dsonar.scm.revision=$revision" \
      -Dsonar.qualitygate.wait=true -Dsonar.scanner.responseTimeout=300 \
      -Dsonar.scanner.socketTimeout=300 \
      "-Dsonar.python.coverage.reportPaths=$PWD/coverage/python-sonar.xml" \
      "-Dsonar.javascript.lcov.reportPaths=$PWD/coverage/hull-studio.lcov" \
      "-Dsonar.coverageReportPaths=$PWD/coverage/branding-sonar.xml" \
      "-Dsonar.rust.lcov.reportPaths=$PWD/coverage/lcov.info" \
      "-Dsonar.rust.clippyReport.reportPaths=$PWD/coverage/clippy.json"
    exit
    ;;
  rust|check|ci) ;;
  *) printf '%s\n' 'Usage: macos_quality.sh [check|ci|rust|sonar]' >&2; exit 2 ;;
esac

rm -f "$revision_file" "$manifest"
if [[ "$mode" == check ]]; then
  prepare_snapshot "$commit"
  export CARGO_TARGET_DIR="$root/target/meridian-dev-quality"
fi

toolchain=$("$python" -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]["channel"])')
if [[ "$mode" == check ]]; then
  make docs-check
  rustup run "$toolchain" cargo fmt -- --check
fi
rustup run "$toolchain" cargo llvm-cov --workspace --locked --lcov --output-path coverage/lcov.info
rustup run "$toolchain" cargo clippy --workspace --all-targets --locked --message-format=json -- -D warnings > coverage/clippy.json
rustup run "$toolchain" cargo build --locked -p meridian-hull-tool
PYTHON="$python" COVERAGE_FILE=coverage/python-coverage.data \
  bash .github/scripts/collect_studio_coverage.sh "${CARGO_TARGET_DIR:-target}/debug/meridian-hull-tool"
if [[ "$mode" == rust ]]; then
  exit
fi

"$python" -B crates/meridian-geometry/tools/verify_section_source.py --fetch-history
if [[ "$mode" == ci ]]; then
  export COVERAGE_FILE="$PWD/coverage/python-suite.data"
else
  export COVERAGE_FILE="$work/python-suite.data"
fi
# A single shard runs the full suite and checks every transitive replay pin.
COVERAGE_CORE=sysmon "$python" -B -m coverage run .github/scripts/python_ci_suite.py shard 0 1
suite_coverage=$COVERAGE_FILE
export COVERAGE_FILE="$PWD/coverage/python-coverage.data"
"$python" -B .github/scripts/combine_ci_python_coverage.py "$COVERAGE_FILE" "$suite_coverage" coverage/python-coverage.data.studio
"$python" -B -m coverage xml -o coverage/python.xml
make hull-studio-coverage branding-coverage PYTHON="$python"

if [[ "$(git rev-parse HEAD)" != "$commit" || -n "$(git status --porcelain)" ]]; then
  printf '%s\n' 'The isolated coverage source changed while checks were running.' >&2
  exit 1
fi
if [[ "$mode" == ci ]]; then
  "$python" -B -m coverage report tools/measure_goshawk_surface_fit.py
  exit
fi
make coverage-paths PYTHON="$python"

publication="$work/publication"
mkdir -p "$publication/coverage"
rebind_reports "$snapshot" "$root" "$publication"
validate_paths "$revision_file" "$manifest" "$archive"
mkdir -p "$root/target/meridian-dev"
"$python" -B - "$root" "$publication" "$commit" "$revision_file" "$manifest" "$archive" "${reports[@]}" <<'PYTHON'
import hashlib
import os
from pathlib import Path
import sys
from zipfile import ZIP_DEFLATED, ZipFile

sys.path.insert(0, str(Path.cwd() / ".github/scripts"))
from coverage_workspace import workspace_path

root, stage = map(Path, sys.argv[1:3])
commit, revision, manifest, archive, *reports = sys.argv[3:]
outputs = {name: workspace_path(name, root) for name in (*reports, archive, manifest, revision)}
(stage / revision).write_text(f"{commit}\n{root}\n", encoding="utf-8")
proofs = []
for relative in (*reports, revision):
    with (stage / relative).open("rb") as report:
        proofs.append(f"{hashlib.file_digest(report, 'sha256').hexdigest()}  {relative}\n")
(stage / manifest).write_text("".join(proofs), encoding="ascii")
package = stage / Path(archive).name
with ZipFile(package, "x", compression=ZIP_DEFLATED) as output:
    for name in (*reports, revision, manifest):
        output.write(stage / name, name)
for name in reports:
    os.replace(stage / name, outputs[name])
os.replace(package, outputs[archive])
os.replace(stage / manifest, outputs[manifest])
os.replace(stage / revision, outputs[revision])
PYTHON
printf 'Reports: %s\n' "$archive"
