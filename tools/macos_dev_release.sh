#!/usr/bin/env bash
set -euo pipefail

case "${1:-}" in
  "") install_app=false ;;
  --install) install_app=true ;;
  *) printf '%s\n' 'Usage: bash tools/macos_dev_release.sh [--install]' >&2; exit 2 ;;
esac
if [[ $# -gt 1 || "$(uname -s)" != Darwin || "$(uname -m)" != arm64 ]]; then
  printf '%s\n' 'The Dev app builds on Apple silicon macOS.' >&2
  exit 2
fi

# Include the actual bytes of changed tracked and untracked source files.
# The Git status alone cannot distinguish two edits to an already-dirty file.
source_fingerprint() {
  python3 - <<'PYTHON'
import hashlib
import os
from pathlib import Path
import subprocess

unstaged = subprocess.check_output([
    "git", "ls-files", "-z", "--modified", "--deleted", "--others", "--exclude-standard",
])
staged = subprocess.check_output([
    "git", "diff", "--cached", "--name-only", "--no-renames", "-z", "HEAD",
])
paths = sorted(set((unstaged + staged).split(b"\0")) - {b""})
digest = hashlib.sha256()
for name in paths:
    path = Path(os.fsdecode(name))
    digest.update(name + b"\0")
    if path.is_symlink():
        digest.update(b"link\0" + os.fsencode(os.readlink(path)) + b"\0")
    elif path.is_file():
        with path.open("rb") as source:
            digest.update(b"file\0" + hashlib.file_digest(source, "sha256").digest())
    elif path.exists():
        raise ValueError(f"Unsupported Dev source path: {path}")
    else:
        digest.update(b"missing\0")
state = "dirty" if paths else "clean"
print(f"{state}:{digest.hexdigest()}")
PYTHON
}

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
target=$(python3 - "${CARGO_TARGET_DIR:-"$root/target"}" <<'PYTHON'
from pathlib import Path
import subprocess
import sys

target = Path(sys.argv[1]).resolve()
root = Path.cwd()
if target == root:
    sys.exit("The Dev build output directory cannot be the checkout root.")
if target.is_relative_to(root):
    relative = target.relative_to(root).as_posix() + "/"
    ignored = subprocess.run(["git", "check-ignore", "-q", "--no-index", "--", relative], check=False)
    tracked = subprocess.check_output(["git", "--literal-pathspecs", "ls-files", "-z", "--", relative])
    if ignored.returncode or tracked:
        sys.exit("Use an ignored build output directory or one outside the checkout.")
print(target)
PYTHON
)
commit=$(git rev-parse HEAD)
source_before=$(source_fingerprint)
toolchain=$(python3 -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]["channel"])')
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
revision=$commit
if [[ "$source_before" == dirty:* ]]; then
  revision="$revision (local changes SHA-256: ${source_before#dirty:})"
fi

architecture=aarch64-apple-darwin
checkout_key=$(printf '%s' "$root" | /usr/bin/shasum -a 256)
build_target="$target/meridian-dev-cargo/${checkout_key%% *}"
output="$target/meridian-dev"
mkdir -p "$output" "$build_target"
build_lock="$output/.package-lock"
if ! mkdir "$build_lock"; then
  printf '%s\n' 'A Dev build is already using this package output directory.' >&2
  exit 1
fi
work=
install_dir=
install_lock=
cleanup() {
  if [[ -n "$install_dir" ]]; then
    if [[ -d "$install_dir/previous.app" && ! -e "$destination" && ! -L "$destination" ]]; then
      mv "$install_dir/previous.app" "$destination" || return
    fi
    rm -rf "$install_dir"
  fi
  if [[ -n "$install_lock" ]]; then
    rmdir "$install_lock"
  fi
  if [[ -n "$work" ]]; then
    rm -rf "$work"
  fi
  rmdir "$build_lock"
}
trap cleanup EXIT

rustup run "$toolchain" cargo build --release --locked --target "$architecture" --target-dir "$build_target" -p meridian-desktop
work=$(mktemp -d "$output/build.XXXXXXXX")
app="$work/Meridian Dev.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$build_target/$architecture/release/meridian-desktop" "$app/Contents/MacOS/meridian-desktop"
cp crates/meridian-desktop/assets/branding/meridian.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/"
python3 -B tools/macos_dev_notices.py "$app/Contents/Resources/Notices"
source_after=$(source_fingerprint)
if [[ "$(git rev-parse HEAD)" != "$commit" || "$source_after" != "$source_before" ]]; then
  printf '%s\n' 'The source changed during the Dev build. Build again from a steady checkout.' >&2
  exit 1
fi
cat > "$app/Contents/MacOS/LaunchMeridianDev" <<'LAUNCHER'
#!/bin/sh
set -eu
exec "$(dirname "$0")/meridian-desktop" --save-dir "$HOME/Library/Application Support/Meridian Dev"
LAUNCHER
chmod 755 "$app/Contents/MacOS/LaunchMeridianDev"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>io.github.stephenlclarke.meridian.dev</string>
  <key>CFBundleName</key><string>Meridian Dev</string>
  <key>CFBundleDisplayName</key><string>Meridian Dev</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>LaunchMeridianDev</string>
  <key>CFBundleIconFile</key><string>meridian.icns</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
printf '%s\n' "$revision" > "$app/Contents/Resources/source-revision.txt"

/usr/bin/plutil -lint "$app/Contents/Info.plist"
/usr/bin/codesign --force --sign - "$app/Contents/MacOS/meridian-desktop"
/usr/bin/codesign --force --sign - "$app"
/usr/bin/codesign --verify --deep --strict "$app"
/usr/bin/ditto -c -k --keepParent "$app" "$work/Meridian-Dev-macos-arm64.zip"
mv -f "$work/Meridian-Dev-macos-arm64.zip" "$output/Meridian-Dev-macos-arm64.zip"
/usr/bin/shasum -a 256 "$output/Meridian-Dev-macos-arm64.zip"

if "$install_app"; then
  mkdir -p "$HOME/Applications"
  lock="$HOME/Applications/.meridian-dev-install"
  if ! mkdir "$lock"; then
    printf '%s\n' "Another Meridian Dev deployment holds $lock." >&2
    exit 1
  fi
  install_lock=$lock
  destination="$HOME/Applications/Meridian Dev.app"
  if [[ -L "$destination" || ( -e "$destination" && ! -d "$destination" ) ]]; then
    printf 'Refusing to replace %s\n' "$destination" >&2
    exit 1
  fi
  if [[ -d "$destination" ]]; then
    identifier=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$destination/Contents/Info.plist")
    if [[ "$identifier" != io.github.stephenlclarke.meridian.dev ]]; then
      printf 'Refusing to replace a different app at %s\n' "$destination" >&2
      exit 1
    fi
  fi
  install_dir=$(mktemp -d "$HOME/Applications/.meridian-dev.XXXXXXXX")
  /usr/bin/ditto "$app" "$install_dir/Meridian Dev.app"
  /usr/bin/codesign --verify --deep --strict "$install_dir/Meridian Dev.app"
  if [[ -d "$destination" ]]; then
    mv "$destination" "$install_dir/previous.app"
  fi
  mv "$install_dir/Meridian Dev.app" "$destination"
  printf 'Installed %s\n' "$destination"
fi
