#!/bin/bash
# Run as the administrator of the clean Tart guest through tart exec.
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin

[[ "$(/usr/bin/uname -m)" == arm64 ]]
[[ "$(/usr/sbin/sysctl -n hw.model)" == VirtualMac* ]]
[[ ! -e /Users/sclarke ]]
[[ ! -e '/Volumes/My Shared Files' ]]
[[ -z "${SSH_AUTH_SOCK:-}${GH_TOKEN:-}${GITHUB_TOKEN:-}" ]]
if grep -qi virtiofs <<< "$(mount)"; then
  echo 'Provisioning requires a guest with no shared filesystems.' >&2
  exit 1
fi
sudo -n true
sudo -n networksetup -setdnsservers Ethernet 1.1.1.1 8.8.8.8
sudo -n launchctl disable system/com.openssh.sshd

account=meridianci
home=/Users/meridianci
prefix=/opt/meridian-ci
if ! id "$account" >/dev/null 2>&1; then
  [[ -z "$(dscl . -search /Users UniqueID 550)" ]]
  sudo -n dscl . -create "/Users/$account"
  sudo -n dscl . -create "/Users/$account" UniqueID 550
  sudo -n dscl . -create "/Users/$account" PrimaryGroupID 20
  sudo -n dscl . -create "/Users/$account" NFSHomeDirectory "$home"
  sudo -n dscl . -create "/Users/$account" UserShell /bin/bash
  sudo -n dscl . -create "/Users/$account" Password '*'
fi
sudo -n install -d -o "$account" -g staff -m 0700 "$home" "$home/actions-runner"
sudo -n install -d -o root -m 0755 "$prefix" "$prefix/bin" "$prefix/python"
# SonarScanner verifies its distribution with GnuPG. Install it inside the image.
sudo -n -u admin env -i HOME=/Users/admin USER=admin LOGNAME=admin \
  PATH=/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin HOMEBREW_NO_AUTO_UPDATE=1 \
  /opt/homebrew/bin/brew install --force-bottle gnupg
sudo -n -u "$account" /opt/homebrew/bin/gpg --version
sudo -n -u "$account" /opt/homebrew/bin/dirmngr --version

sudo -n tee "$prefix/bin/seal-guest" >/dev/null <<'SEAL'
#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
# Disable the public bootstrap login shipped with the Cirrus base image.
pwpolicy -u admin -disableuser >/dev/null
defaults delete /Library/Preferences/com.apple.loginwindow autoLoginUser 2>/dev/null || true
rm -f /etc/kcpassword
SEAL
sudo -n chmod 0555 "$prefix/bin/seal-guest"

if sudo -n -u "$account" sudo -n true 2>/dev/null; then
  echo 'The guest runner account must be a standard user.' >&2
  exit 1
fi

scratch=$(mktemp -d /private/tmp/meridian-guest-setup.XXXXXXXX)
trap 'rm -rf "$scratch"' EXIT
chmod 0755 "$scratch"
download() {
  local url=$1 output=$2 digest=$3
  curl --proto '=https' -fLsS --retry 3 --max-time 300 "$url" -o "$output"
  printf '%s  %s\n' "$digest" "$output" | shasum -a 256 -c -
}

uv_release=https://github.com/astral-sh/uv/releases/download/0.14.0/uv-aarch64-apple-darwin.tar.gz
download "$uv_release" "$scratch/uv.tar.gz" 9f29a3f22aff771cb5695eb5e3f77e359177e6d09ea0278b0aa3928ec6b63fb1
tar -xf "$scratch/uv.tar.gz" -C "$scratch"
sudo -n install -m 0555 "$scratch/uv-aarch64-apple-darwin/uv" "$prefix/bin/uv"
sudo -n env UV_PYTHON_INSTALL_DIR="$prefix/python" "$prefix/bin/uv" python install --no-bin 3.13.18
python=$(sudo -n env UV_PYTHON_INSTALL_DIR="$prefix/python" "$prefix/bin/uv" python find --managed-python 3.13.18)
case "$python" in "$prefix"/python/*) ;; *) exit 1;; esac
sudo -n ln -sfn "$python" "$prefix/bin/python3.13"
sudo -n ln -sfn "$python" "$prefix/bin/python3"
sudo -n ln -sfn "$python" "$prefix/bin/python"

runner_release=https://github.com/actions/runner/releases/download/v2.338.2/actions-runner-osx-arm64-2.338.2.tar.gz
download "$runner_release" "$scratch/runner.tar.gz" 25a065af409ffa317ab4d5a3b614dd15fc9c40f2172bc1b35a1b1258e919a388
sudo -n -u "$account" tar -xf "$scratch/runner.tar.gz" -C "$home/actions-runner"
sudo -n ln -sfn "$home/actions-runner/externals/node24/bin/node" "$prefix/bin/node"
sudo -n -u "$account" /bin/test -x "$prefix/bin/node"

agent_release=https://github.com/openai/tart-guest-agent/releases/download/v0.16.0/tart-guest-agent-darwin-all.tar.gz
download "$agent_release" "$scratch/guest-agent.tar.gz" eba1075696c9ef92fd9da6a7d66e2fcaf999f12ea313d83630dea994cfbc459d
tar -xf "$scratch/guest-agent.tar.gz" -C "$scratch" tart-guest-agent
sudo -n install -m 0555 "$scratch/tart-guest-agent" "$prefix/bin/tart-guest-agent"

rustup_url=https://static.rust-lang.org/rustup/dist/aarch64-apple-darwin/rustup-init
digest=$(curl --proto '=https' -fLsS --retry 3 "$rustup_url.sha256" | cut -d ' ' -f 1)
download "$rustup_url" "$scratch/rustup-init" "$digest"
chmod 0755 "$scratch/rustup-init"
sudo -n -u "$account" env -i HOME="$home" USER="$account" LOGNAME="$account" PATH="$PATH" \
  "$scratch/rustup-init" -y --no-modify-path --profile minimal --default-toolchain 1.99.0 \
  --component clippy --component rustfmt

sudo -n tee "$prefix/bin/verify-job.sh" >/dev/null <<'HOOK'
#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
reject_job() {
  echo 'Stopping the runner worker before it can execute an unexpected job.' >&2
  # A failed hook alone still permits steps that run after a failure.
  # macOS pkill ignores ancestors, including the worker that starts this hook.
  local worker
  while IFS= read -r worker; do
    kill -KILL "$worker" || true
  done < <(/bin/ps -axo uid=,pid=,comm= | /usr/bin/awk -v uid="$(/usr/bin/id -u)" \
    '$1 == uid && $NF ~ /(^|\/)Runner[.]Worker$/ {print $2}')
}
trap reject_job EXIT
[[ "$(uname -m)" == arm64 && "$(id -un)" == meridianci ]]
[[ ! -e /Users/sclarke && ! -e '/Volumes/My Shared Files' ]]
[[ -z "${SSH_AUTH_SOCK:-}${GH_TOKEN:-}${GITHUB_TOKEN:-}" ]]
if grep -qi virtiofs <<< "$(mount)" || sudo -n true 2>/dev/null; then
  echo 'The Meridian guest has a shared filesystem or passwordless administrator access.' >&2
  exit 1
fi
read -r run attempt revision event job < /opt/meridian-ci/expected-job
if [[ "${GITHUB_REPOSITORY_ID:-}" != 1458978069 || "${GITHUB_JOB:-}" != "$job" ||
      "${GITHUB_RUN_ID:-}" != "$run" || "${GITHUB_RUN_ATTEMPT:-}" != "$attempt" ||
      "${GITHUB_EVENT_NAME:-}" != "$event" ]]; then
  echo 'This VM is reserved for another Meridian job.' >&2
  exit 1
fi
if [[ "$event" == push ]]; then
  test "$GITHUB_REF" = refs/heads/main
  test "$GITHUB_SHA" = "$revision"
else
  /opt/meridian-ci/bin/python3.13 -I - "$revision" "$GITHUB_EVENT_PATH" <<'PY'
import json
import sys
from pathlib import Path

pull = json.loads(Path(sys.argv[2]).read_text())["pull_request"]
if (pull["head"]["sha"] != sys.argv[1] or pull["head"]["repo"]["id"] != 1458978069
        or pull["base"]["ref"] != "main" or pull["user"]["id"] != 22142777):
    raise SystemExit("The pull request does not match the authorised Meridian revision.")
PY
fi
trap - EXIT
echo 'Meridian guest verified the assigned job.'
HOOK

sudo -n tee "$prefix/bin/run-job" >/dev/null <<'RUN'
#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
test "$(id -u)" -eq 0
prepare_guest() {
  local rpc
  rpc=$(launchctl print system/com.stephenclarke.meridian-guest-rpc)
  grep -Fq 'program = /opt/meridian-ci/bin/tart-guest-agent' <<< "$rpc"
  [[ "$(/opt/meridian-ci/bin/tart-guest-agent --version)" == 'tart-guest-agent version 0.16.0'* ]]
  /opt/meridian-ci/bin/seal-guest
  if [[ "$(stat -f %Su /dev/console)" == admin ]]; then
    # Some cloned images retain a console session even after automatic login is disabled.
    launchctl bootout "gui/$(id -u admin)" || true
    for attempt in {1..10}; do
      if [[ "$(stat -f %Su /dev/console)" != admin ]]; then
        return
      fi
      sleep 1
    done
    echo 'The image administrator still has a console session.' >&2
    return 1
  fi
}
if [[ "$#" -eq 1 && "$1" == --prepare ]]; then
  prepare_guest
  printf '%s\n' meridian-admission-v7
  exit 0
fi
test "$#" -eq 5
[[ "$1" =~ ^[0-9]+$ && "$2" =~ ^[0-9]+$ && "$3" =~ ^[0-9a-f]{40}$ ]]
case "$4:$5" in
  push:reuse|push:sonar|push:docs|push:rust|push:coverage|pull_request:docs|pull_request:rust|pull_request:coverage) ;;
  *) exit 1 ;;
esac
prepare_guest >/dev/null
umask 022
printf '%s %s %s %s %s\n' "$1" "$2" "$3" "$4" "$5" > /opt/meridian-ci/expected-job
printf '%s\n' meridian-admission-v7
exec /usr/bin/sudo -n -u meridianci /usr/bin/env -i \
  HOME=/Users/meridianci USER=meridianci LOGNAME=meridianci \
  PATH=/Users/meridianci/.cargo/bin:/opt/meridian-ci/bin:/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin \
  ACTIONS_RUNNER_HOOK_JOB_STARTED=/opt/meridian-ci/bin/verify-job.sh \
  /bin/bash -c 'set -eu; umask 077; cd "$HOME/actions-runner"; IFS= read -r registration; exec ./run.sh --jitconfig "$registration"'
RUN
sudo -n chmod 0555 "$prefix/bin/verify-job.sh" "$prefix/bin/run-job"
sudo -n -u "$account" "$prefix/bin/python3.13" --version
sudo -n -u "$account" "$prefix/bin/node" --version
sudo -n -u "$account" env HOME="$home" "$home/.cargo/bin/rustc" +1.99.0 --version

# Start only the host's virtual-socket command service on boot. It does not need a GUI login.
daemon=/Library/LaunchDaemons/com.stephenclarke.meridian-guest-rpc.plist
sudo -n tee "$daemon" >/dev/null <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.stephenclarke.meridian-guest-rpc</string>
  <key>ProgramArguments</key>
  <array>
    <string>/opt/meridian-ci/bin/tart-guest-agent</string>
    <string>--run-rpc</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
</dict>
</plist>
PLIST
sudo -n chown root:wheel "$daemon"
sudo -n chmod 0644 "$daemon"
plutil -lint "$daemon"
sudo -n rm -f /Library/LaunchAgents/org.cirruslabs.tart-guest-agent.plist
sudo -n "$prefix/bin/seal-guest"
sync
