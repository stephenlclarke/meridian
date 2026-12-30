#!/usr/bin/env bash
set -euo pipefail
mkdir -p coverage
game() {
  bash .github/scripts/collect_rust_coverage.sh &&
    cargo clippy --workspace --all-targets --locked --message-format=json -- -D warnings > coverage/clippy.json
}
# Keep release tooling separate from the instrumented game workspace.
tools() {
  export CARGO_TARGET_DIR="$PWD/target/release-tools"
  cargo build --locked --release -p meridian-geometry --bin hull-measure
  cargo build --locked -p meridian-hull-tool
  export MERIDIAN_CONTACTS_EXE="$CARGO_TARGET_DIR/release/hull-measure"
  export MERIDIAN_STUDIO_VALIDATOR="$CARGO_TARGET_DIR/debug/meridian-hull-tool"
  export MERIDIAN_GEOMETRY_XTASK="$CARGO_TARGET_DIR/debug/xtask"
  cargo build --locked --manifest-path tools/xtask/Cargo.toml
  "$MERIDIAN_GEOMETRY_XTASK" hull-replay
  cargo llvm-cov --locked --features fleet-replay --lcov --manifest-path tools/xtask/Cargo.toml \
    --output-path "$PWD/coverage/studio.lcov" -- --test-threads=4
  "$MERIDIAN_GEOMETRY_XTASK" studio-coverage coverage/studio.lcov
}
case "${COVERAGE_LANE:-full}" in
  linux) game; exit ;;
  full) ;;
  *) exit 2 ;;
esac
case "${COVERAGE_SCHEDULE:?}" in
  parallel)
    (set -e; tools) > coverage/tool-tests.log 2>&1 &
    pid=$!
    result=0
    game || result=$?
    wait "$pid" || result=$?
    tail -n 10 coverage/tool-tests.log
    exit "$result"
    ;;
  serial) game; (tools) ;;
  *) exit 2 ;;
esac
