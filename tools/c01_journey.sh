#!/usr/bin/env bash
# Use the pre-commission career fixture and new simulator saves only.
set -euo pipefail
cd "$(dirname "$0")/.."
source .github/scripts/macos_toolchain.sh
pin_mac_rust "$(awk -F'"' '/^channel *=/ {print $2}' rust-toolchain.toml)"
case "${1:-}" in
    "") profile=test ;;
    --release) profile=release ;;
    *) echo "Usage: $0 [--release]" >&2; exit 2 ;;
esac
mkdir -p target
run=$(mktemp -d "$PWD/target/c01-journey.XXXXXXXX")
echo "C01 scratch saves and logs in $run"
export MERIDIAN_GLASS_CHECKPOINTS="$run" MERIDIAN_SOREL_SAVE="$run/sorel" MERIDIAN_VENN_SAVE="$run/venn"
cargo test --locked --profile "$profile" -p meridian-core --lib glass_meridian_both_archives -- --nocapture 2>&1 | tee "$run/flight.log"
test -s "$run/venn" && test -s "$run/sorel" || exit 1
cargo test --locked --profile "$profile" -p meridian-desktop glass_meridian_earned_audit -- --ignored 2>&1 | tee "$run/desktop.log"
grep -q '^test .*::glass_meridian_earned_audit_and_both_archive_choices ... ok' "$run/desktop.log"
