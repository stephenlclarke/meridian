#!/usr/bin/env bash
set -euo pipefail

python=${PYTHON:-python3}
mode=${1:-check}
reports=(coverage/lcov.info coverage/clippy.json coverage/python-sonar.xml
         coverage/hull-studio.lcov coverage/branding-sonar.xml)
revision_file=coverage/dev-macos-revision
manifest=coverage/dev-macos.sha256
work=

mkdir -p coverage
lock=coverage/.dev-macos-lock
if ! mkdir "$lock"; then
  printf '%s\n' 'Another local Mac check or Sonar scan is using the coverage reports in this checkout.' >&2
  exit 1
fi
cleanup() {
  if [[ -n "$work" ]]; then
    rm -rf "$work"
  fi
  rmdir "$lock"
}
trap cleanup EXIT

case "$mode" in
  sonar)
    revision=$(git rev-parse HEAD)
    if [[ "$(git symbolic-ref -q HEAD)" != refs/heads/main || -n "$(git status --porcelain)" ]]; then
      printf '%s\n' 'Sonar publication requires a clean checkout of main.' >&2
      exit 1
    fi
    remote=$(git ls-remote --exit-code origin refs/heads/main)
    if [[ "${remote%%$'\t'*}" != "$revision" ]]; then
      printf '%s\n' 'Local main must match the published main commit.' >&2
      exit 1
    fi
    if [[ ! -f "$revision_file" || "$(cat "$revision_file")" != "$revision" ]] ||
        ! cmp -s "$manifest" <(/usr/bin/shasum -a 256 "${reports[@]}"); then
      printf '%s\n' 'Run make dev-macos-check on this commit before publishing its coverage.' >&2
      exit 1
    fi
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
  rust|check) ;;
  *) printf '%s\n' 'Usage: macos_quality.sh [check|rust|sonar]' >&2; exit 2 ;;
esac

rm -f "$revision_file" "$manifest"
commit=$(git rev-parse HEAD)
revision=$commit
if [[ -n "$(git status --porcelain)" ]]; then
  revision="$commit (local changes)"
fi

toolchain=$("$python" -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]["channel"])')
if [[ "$mode" == check ]]; then
  rustup run "$toolchain" cargo fmt -- --check
  rustup run "$toolchain" cargo check --workspace --all-targets --locked
fi
rustup run "$toolchain" cargo llvm-cov --workspace --locked --lcov --output-path coverage/lcov.info
rustup run "$toolchain" cargo clippy --workspace --all-targets --locked --message-format=json -- -D warnings > coverage/clippy.json
if [[ "$mode" == rust ]]; then
  exit
fi

"$python" -B crates/meridian-geometry/tools/verify_section_source.py --fetch-history
work=$(mktemp -d "$PWD/coverage/python-dev.XXXXXXXX")
export COVERAGE_FILE="$work/.coverage"
COVERAGE_CORE=sysmon "$python" -B -m coverage run -m unittest discover -s tools -p 'test_*.py' -v
"$python" -B -m coverage xml -o coverage/python.xml
make coverage-paths hull-studio-coverage branding-coverage PYTHON="$python"

if [[ "$(git rev-parse HEAD)" != "$commit" ]]; then
  printf '%s\n' 'The source commit changed while coverage was running.' >&2
  exit 1
fi
if [[ -n "$(git status --porcelain)" ]]; then
  revision="$commit (local changes)"
fi
for report in "${reports[@]}"; do
  if [[ ! -s "$report" ]]; then
    printf 'Missing coverage report %s\n' "$report" >&2
    exit 1
  fi
done
printf '%s\n' "$revision" > "$revision_file"
/usr/bin/shasum -a 256 "${reports[@]}" > "$manifest"
mkdir -p target/meridian-dev
/usr/bin/zip -q "$work/Meridian-Dev-Coverage.zip" "${reports[@]}" "$revision_file" "$manifest"
mv -f "$work/Meridian-Dev-Coverage.zip" target/meridian-dev/
printf '%s\n' 'Reports: target/meridian-dev/Meridian-Dev-Coverage.zip'
