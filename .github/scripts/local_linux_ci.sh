#!/usr/bin/env bash
set -euo pipefail

# Run a command in the isolated guest without forwarding the host environment.
guest() {
  local workdir=$1
  shift
  limactl --tty=false shell --preserve-env=false --workdir "$workdir" "$VM" "$@"
}

# Send the current commit and its complete tree without publishing any refs.
send_source() {
  {
    printf '%s\n' "$HEAD_SHA" "$TREE_SHA"
    git ls-tree -r -t --object-only "$HEAD_SHA"
  } | sort -u | git pack-objects --stdout |
    guest "$GUEST_WORK" bash -c '
      set -euo pipefail
      git init --quiet
      git index-pack --stdin
      printf "%s\n" "$1" > .git/shallow
      git update-ref --no-deref HEAD "$1"
      git -c core.autocrlf=false read-tree --reset -u HEAD
      test "$(git rev-parse HEAD^{tree})" = "$2"
      test -z "$(git status --porcelain)"
      mkdir coverage
      printf "%s %s\n" "$1" "$2" > coverage/source.txt
    ' bash "$HEAD_SHA" "$TREE_SHA"
}

# Accept only a clean source commit and a guest with no shared host mounts.
main() {
  VM=${CI_LINUX_VM:?Set CI_LINUX_VM to an isolated Ubuntu Lima instance}
  guest_python=${CI_LINUX_PYTHON:-python3}
  cd "$(git rev-parse --show-toplevel)"
  if [[ -n $(git status --porcelain) ]]; then
    printf '%s\n' 'Commit the changes before transferring a CI candidate.' >&2
    return 1
  fi
  export GIT_ALLOW_PROTOCOL=file GIT_NO_LAZY_FETCH=1
  HEAD_SHA=$(git rev-parse HEAD)
  TREE_SHA=$(git rev-parse 'HEAD^{tree}')
  GUEST_WORK=$(guest /tmp bash -c '
    set -euo pipefail
    test -z "${SSH_AUTH_SOCK:-}"
    mount_types=$(findmnt -rn -o FSTYPE)
    if grep -Exq "(virtiofs|9p|fuse.sshfs)" <<< "$mount_types"; then
      printf "%s\n" "Remove host shares from the Lima guest first." >&2
      exit 1
    fi
    PATH="$HOME/.cargo/bin:$PATH"
    command -v cargo-llvm-cov >/dev/null
    command -v xvfb-run >/dev/null
    if ! "$1" -c "import coverage, sys; sys.exit(coverage.__version__ != \"7.17.3\")"; then
      printf "%s\n" "Install Coverage.py 7.17.3 in the guest Python environment." >&2
      exit 1
    fi
    mktemp -d /tmp/meridian-ci.XXXXXXXX
  ' bash "$guest_python")
  [[ "$GUEST_WORK" =~ ^/tmp/meridian-ci\.[a-zA-Z0-9]{8}$ ]]
  trap 'guest /tmp rm -rf -- "$GUEST_WORK"' EXIT

  mkdir -p coverage
  local reports result=0
  reports=$(mktemp -d "$PWD/coverage/linux-local.XXXXXXXX")
  printf 'Local Linux reports in %s\n' "$reports"
  send_source
  guest "$GUEST_WORK" bash -c '
    set -euo pipefail
    export PATH="$HOME/.cargo/bin:$PATH"
    export PYTHON="$1" CARGO_NET_OFFLINE=true GIT_ALLOW_PROTOCOL=file GIT_NO_LAZY_FETCH=1
    make fmt-check check
    COVERAGE_LANE=linux bash .github/scripts/collect_coverage.sh
    test -z "$(git status --porcelain)"
  ' bash "$guest_python" 2>&1 | tee "$reports/linux-ci.log" || result=$?
  guest "$GUEST_WORK" tar -czf - coverage > "$reports/coverage.tar.gz"
  return "$result"
}

main "$@"
