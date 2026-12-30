#!/usr/bin/env bash
# Rebuild each checkpoint with the current World. No player profile is read.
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
run=$(mktemp -d "$PWD/target/c08-journey.XXXXXXXX")
echo "C08 scratch checkpoints and logs in $run"
export MERIDIAN_C08_LARERIA_EXPORT="$run/lareria" MERIDIAN_C08_LARERIA_CHECKPOINT="$run/lareria"
export MERIDIAN_C08_CEVILIS_EXPORT="$run/cevilis" MERIDIAN_C08_CEVILIS_CHECKPOINT="$run/cevilis"
export MERIDIAN_C08_ENMADAN_EXPORT="$run/enmadan" MERIDIAN_C08_ENMADAN_CHECKPOINT="$run/enmadan"
export MERIDIAN_C08_EXCHANGE_EXPORT="$run"
export MERIDIAN_C08_INLET_CHECKPOINT="$run/inlet"
export MERIDIAN_C08_CHOICE_CHECKPOINT="$run/choice"
export MERIDIAN_C08_CERTIFIED_CHECKPOINT="$run/certified"
run_test() {
    local package=$1 name=$2
    cargo test --locked --profile "$profile" -p "$package" "$name" -- --include-ignored --nocapture 2>&1 | tee "$run/$name.log"
    grep -q "^test .*::$name.* \.\.\. ok" "$run/$name.log"
}
export MERIDIAN_C08_RESERVE_CHECKPOINT="$run/reserve"
# The recovery career starts from a fresh commander. Do not share exports with the intact route.
(
    unset MERIDIAN_C08_LARERIA_EXPORT MERIDIAN_C08_CEVILIS_EXPORT MERIDIAN_C08_ENMADAN_EXPORT MERIDIAN_C08_EXCHANGE_EXPORT
    export MERIDIAN_C08_RECOVERY_EXPORT="$run"
    run_test meridian-core c08_lost_ark
) &
recovery=$!
for stage in same_physical_ark cevilis_admits original_rescue_launch enron_crew replay_rejects_missing_consent; do
    run_test meridian-core "c08_$stage"
done
wait "$recovery"
for stage in earned_reserve earned_lareria earned_enmadan exchange_keys; do
    run_test meridian-desktop "c08_$stage"
done

# Verify that the standard build offers each action and that cancelling changes nothing.
cargo test --locked --profile "$profile" -p meridian-desktop c08_standard_build_can_ -- --ignored 2>&1 | tee "$run/ordinary.log"
for name in register_reserve accept_lareria_reception accept_enmadan_reception award_accreditation; do
    grep -q "^test .*::c08_standard_build_can_$name \.\.\. ok" "$run/ordinary.log"
done
