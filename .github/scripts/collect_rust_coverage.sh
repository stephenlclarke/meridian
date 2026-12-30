#!/usr/bin/env bash
set -euo pipefail

mkdir -p coverage
# Build the report reader before LLVM sets the workspace instrumentation flags.
checker="$PWD/target/native-verifier"
cargo build --locked --manifest-path tools/xtask/Cargo.toml --target-dir "$checker"
coverage_env=$(cargo llvm-cov show-env --sh)
eval "$coverage_env"
cargo llvm-cov clean --workspace
cargo test --workspace --locked 2>&1 | tee coverage/rust-tests.log
cargo build --locked -p meridian-desktop --bin meridian-desktop --example inspect_commander
target_dir="$CARGO_LLVM_COV_TARGET_DIR"
[[ "$target_dir" = "$PWD/target" ]]
cargo build --locked -p meridian-hull-tool
if [[ "${COVERAGE_LANE:-full}" == linux ]]; then
  bash .github/scripts/collect_studio_coverage.sh "$target_dir/debug/meridian-hull-tool"
fi
mapfile -t lavapipe < <(dpkg -L mesa-vulkan-drivers | grep -E '/lvp_icd(\.[^.]+)?\.json$')
[[ "${#lavapipe[@]}" -eq 1 ]]
[[ -f "${lavapipe[0]}" ]]
VK_DRIVER_FILES="${lavapipe[0]}" VK_ICD_FILENAMES="${lavapipe[0]}" WINIT_X11_SCALE_FACTOR=1 \
  xvfb-run --auto-servernum --error-file=coverage/xvfb.log \
  --server-args="-screen 0 1600x900x24 -dpi 96 -nolisten tcp -noreset" \
  "$checker/debug/xtask" native-x11
llvm_bin="$(rustc --print target-libdir)/../bin"
"$llvm_bin/llvm-profdata" merge -sparse coverage/native/desktop-[0-9]*.profraw \
  -o coverage/native/desktop.profdata
"$llvm_bin/llvm-cov" export "$target_dir/debug/meridian-desktop" \
  -instr-profile=coverage/native/desktop.profdata -format=lcov > coverage/native/desktop.lcov
mule_profiles=(coverage/native/desktop-mule-*.profraw)
[[ "${#mule_profiles[@]}" -eq 1 ]]
[[ -s "${mule_profiles[0]}" ]]
"$llvm_bin/llvm-profdata" merge -sparse "${mule_profiles[0]}" \
  -o coverage/native/mule-desktop.profdata
"$llvm_bin/llvm-cov" export "$target_dir/debug/meridian-desktop" \
  -instr-profile=coverage/native/mule-desktop.profdata -format=lcov > coverage/native/mule-desktop.lcov
set -o pipefail
"$checker/debug/xtask" native-coverage \
  | tee coverage/native/native-line-gates.txt
cp coverage/native/desktop-*.profraw "$(dirname "$LLVM_PROFILE_FILE")/"
cargo llvm-cov report --workspace --lcov --output-path coverage/lcov.info
