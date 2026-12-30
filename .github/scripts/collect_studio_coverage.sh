#!/usr/bin/env bash
set -euo pipefail
[[ "$PWD" == "$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd -P)" ]]
export MERIDIAN_STUDIO_VALIDATOR="${1:?Specify the locked meridian-hull-tool binary}"
[[ -x "$MERIDIAN_STUDIO_VALIDATOR" && ! -L coverage ]]
mkdir -p coverage
work=$(mktemp -d "$PWD/coverage/studio.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
# Keep the editor child processes instrumented, separate from game coverage.
unset RUSTFLAGS RUSTDOCFLAGS LLVM_PROFILE_FILE CARGO_LLVM_COV_TARGET_DIR CARGO_LLVM_COV CARGO_ENCODED_RUSTFLAGS
cargo llvm-cov --manifest-path tools/xtask/Cargo.toml --locked --lcov \
  --output-path "$work/studio.lcov" -- studio:: 2>&1 | tee "$work/studio-smoke.log"
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- studio-coverage "$work/studio.lcov" | tee "$work/studio-http-coverage.txt"
for file in studio.lcov studio-smoke.log studio-http-coverage.txt; do
  [[ ! -L "coverage/$file" && ! -d "coverage/$file" ]]
  mv "$work/$file" "coverage/$file"
done
