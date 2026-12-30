#!/usr/bin/env bash
set -euo pipefail

mode=${1:-check}
reports=(coverage/lcov.info coverage/clippy.json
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
  local path
  for path in "$@"; do
    [[ "$path" != /* && "/$path/" != */../* ]] || return 1
    while :; do
      if [[ -L "$root/$path" ]]; then
        printf 'Unsafe coverage path %s\n' "$path" >&2
        return 1
      fi
      [[ "$path" == */* ]] || break
      path=${path%/*}
    done
  done
}

validate_paths coverage coverage/fleet-cache.json coverage/geometry.json coverage/rust-geometry.json "$revision_file" "$manifest" "${reports[@]}"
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
  work=$(mktemp -d "$root/coverage/dev-macos.XXXXXXXX")
  git worktree add --detach "$work/source" "$commit"
  snapshot="$work/source"
  cd "$snapshot"
  mkdir -p coverage
}

# Preserve measured results while moving absolute source paths between checkouts.
rebind_reports() {
  "$xtarget/debug/xtask" dev reports rebind "$1" "$2" "$3" "${reports[@]}"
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
    xtarget="$root/target/meridian-dev-quality/xtask"
    cargo build --locked --manifest-path tools/xtask/Cargo.toml --target-dir "$xtarget"
    rebind_reports "$root" "$snapshot" "$snapshot"
    "$xtarget/debug/xtask" sonar-policy
    sonar-scanner "-Dsonar.projectVersion=$revision" "-Dsonar.scm.revision=$revision" \
      -Dsonar.qualitygate.wait=true -Dsonar.scanner.responseTimeout=300 \
      -Dsonar.scanner.socketTimeout=300 \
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

toolchain=$(awk -F'"' '/^channel *=/ {print $2}' rust-toolchain.toml)
# shellcheck source=.github/scripts/macos_toolchain.sh
source .github/scripts/macos_toolchain.sh
pin_mac_rust "$toolchain"
if [[ "$mode" == check ]]; then
  make docs-check
  rustup run "$toolchain" cargo fmt -- --check
fi
xtarget="${CARGO_TARGET_DIR:-$PWD/target}/xtask"
xtask_manifest=tools/xtask/Cargo.toml
export MERIDIAN_XTASK_ROOT="$PWD"
evidence=.github/scripts/evidence/Cargo.toml
evidence_target="${CARGO_TARGET_DIR:-$PWD/target}/evidence"
cargo fmt --manifest-path "$evidence" -- --check
cargo clippy --locked --manifest-path "$evidence" --all-targets --target-dir "$evidence_target" --message-format=json -- -D warnings > coverage/evidence-clippy.json
CARGO_TARGET_DIR="$evidence_target" cargo llvm-cov --manifest-path "$evidence" --locked --lcov --output-path "$PWD/coverage/evidence.lcov"
grep -q "scripts/evidence/src/" coverage/evidence.lcov
cargo fmt --manifest-path "$xtask_manifest" -- --check
cargo clippy --manifest-path "$xtask_manifest" --locked --all-targets --features fleet-replay --target-dir "$xtarget" \
  --message-format=json -- -D warnings > coverage/xtask-clippy.json
cargo build --manifest-path "$xtask_manifest" --locked --target-dir "$xtarget"
"$xtarget/debug/xtask" quality "$mode" "$root/coverage" "$toolchain"
grep -q 'tools/xtask/src/' coverage/xtask.lcov
printf '\n' >> coverage/lcov.info
cat coverage/xtask.lcov coverage/evidence.lcov >> coverage/lcov.info
cat coverage/xtask-clippy.json coverage/evidence-clippy.json >> coverage/clippy.json
if [[ "$mode" == rust ]]; then
  exit
fi

if [[ "$(git rev-parse HEAD)" != "$commit" || -n "$(git status --porcelain)" ]]; then
  printf '%s\n' 'The isolated coverage source changed while checks were running.' >&2
  exit 1
fi
if [[ "$mode" == ci ]]; then
  exit
fi

publication="$work/publication"
mkdir -p "$publication/coverage"
rebind_reports "$snapshot" "$root" "$publication"
validate_paths "$revision_file" "$manifest" "$archive"
mkdir -p "$root/target/meridian-dev"
"$xtarget/debug/xtask" dev reports publish "$root" "$publication" "$commit" "$revision_file" "$manifest" "$archive" "${reports[@]}"
printf 'Reports: %s\n' "$archive"
