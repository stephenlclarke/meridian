#!/usr/bin/env bash
set -euo pipefail

# The extra checkout isolates tests that create fixtures or inspect Git state.
# Relative source paths in .coveragerc let us combine both coverage databases.
mkdir -p coverage
PYTHON=${PYTHON:-python}
export PYTHON

# Run the same instrumented Python suite on macOS and in GitHub CI.
run_python_suite() {
  COVERAGE_CORE=sysmon "$PYTHON" -B -m coverage run --parallel-mode -m unittest discover -s tools -p 'test_*.py' -v
}

# Collect Linux Rust and X11 measurements and keep Clippy on normal compiler flags.
run_rust_suite() {
  # llvm-cov changes Rust flags inside its child shell. Clippy needs normal flags.
  bash .github/scripts/collect_rust_coverage.sh &&
    cargo clippy --workspace --all-targets --locked --message-format=json -- -D warnings > coverage/clippy.json
}

# Store each local Python run in its own directory to keep coverage data fresh.
case "${COVERAGE_LANE:-full}" in
  python)
    work=$(mktemp -d "$PWD/coverage/python-local.XXXXXXXX")
    export COVERAGE_FILE="$work/.coverage"
    printf 'Local Python reports in %s\n' "$work"
    run_python_suite 2>&1 | tee "$work/python-tests.log"
    "$PYTHON" -B -m coverage combine "$work"
    "$PYTHON" -B -m coverage xml -o "$work/python.xml"
    "$PYTHON" -B -m coverage report tools/measure_goshawk_surface_fit.py
    exit
    ;;
  linux)
    export COVERAGE_FILE="$PWD/coverage/.coverage-x11"
    run_rust_suite
    exit
    ;;
  full) ;;
  *)
    printf 'Unknown coverage lane: %s\n' "$COVERAGE_LANE" >&2
    exit 2
    ;;
esac

case "${COVERAGE_SCHEDULE:?}" in
  parallel)
    work=$(mktemp -d)
    git worktree add --quiet --detach "$work/python" HEAD
    trap 'git worktree remove --force "$work/python"; rm -rf -- "$work"' EXIT
    (cd "$work/python" && COVERAGE_FILE="$work/.coverage" run_python_suite) > coverage/python-tests.log 2>&1 &
    python_pid=$!
    rust_status=0
    run_rust_suite || rust_status=$?
    python_status=0
    wait "$python_pid" || python_status=$?
    tail -n 8 coverage/python-tests.log
    if (( rust_status || python_status )); then
      exit 1
    fi
    for shard in "$work"/.coverage.*; do
      filename=${shard##*/}
      mv -- "$shard" "${COVERAGE_FILE:-.coverage}.${filename#.coverage.}"
    done
    ;;
  serial)
    run_rust_suite
    run_python_suite 2>&1 | tee coverage/python-tests.log
    ;;
  *)
    echo "Unknown coverage schedule" >&2
    exit 2
    ;;
esac

"$PYTHON" -m coverage combine
if [[ ! "${COVERAGE_FILE:-.coverage}" -ef coverage/python-coverage.data ]]; then
  cp -- "${COVERAGE_FILE:-.coverage}" coverage/python-coverage.data
fi
"$PYTHON" -m coverage xml -o coverage/python.xml
"$PYTHON" -m coverage report tools/measure_goshawk_surface_fit.py
