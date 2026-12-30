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

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)
cd "$root"
toolchain=$(awk -F'"' '/^channel *=/ {print $2}' rust-toolchain.toml)
# shellcheck source=.github/scripts/macos_toolchain.sh
source .github/scripts/macos_toolchain.sh
pin_mac_rust "$toolchain"
xtarget="$root/tools/xtask/target"
cargo build --locked --manifest-path tools/xtask/Cargo.toml --target-dir "$xtarget"
dev_tool() {
  "$xtarget/debug/xtask" dev "$@"
}
target=$(dev_tool target "${CARGO_TARGET_DIR:-"$root/target"}")
commit=$(git rev-parse HEAD)
source_before=$(dev_tool fingerprint)
version=$(dev_tool version)
revision=$commit
if [[ "$source_before" == dirty:* ]]; then
  revision="$revision (local changes SHA-256: ${source_before#dirty:})"
fi

architecture=aarch64-apple-darwin
checkout_key=$(printf '%s' "$root" | /usr/bin/shasum -a 256)
build_target="$target/meridian-dev-cargo/${checkout_key%% *}"
# Linked worktrees can disappear between builds. Keep the local dependency
# cache across clean checkouts, with a separate lock through packaging.
if [[ -z "${CI:-}" && -z "${CARGO_TARGET_DIR:-}" && "$source_before" == clean:* ]]; then
  repository=$(git rev-parse --path-format=absolute --git-common-dir)
  cache_key=$(printf '%s' "$repository" | /usr/bin/shasum -a 256)
  build_target="$HOME/Library/Caches/Meridian/Dev/${cache_key%% *}/$toolchain/$architecture"
  (umask 077 && mkdir -p "$build_target")
  cache_lock="$build_target/.build.lock"
  if [[ -L "$cache_lock" ]] || ! exec 7>> "$cache_lock" || ! /usr/bin/lockf -s -t 0 7; then
    printf '%s\n' 'Another local Dev build holds the shared compiler cache.' >&2
    exit 1
  fi
fi
output="$target/meridian-dev"
mkdir -p "$output" "$build_target"
build_lock="$output/.package.lock"
if [[ -L "$build_lock" ]] || ! exec 9>> "$build_lock" || ! /usr/bin/lockf -s -t 0 9; then
  printf '%s\n' 'A Dev build is already using this package output directory.' >&2
  exit 1
fi
work=
install_dir=
cleanup() {
  if [[ -n "$install_dir" ]]; then
    if [[ -d "$install_dir/previous.app" && ! -e "$destination" && ! -L "$destination" ]]; then
      mv "$install_dir/previous.app" "$destination" || return
    fi
    rm -rf "$install_dir"
  fi
  if [[ -n "$work" ]]; then
    rm -rf "$work"
  fi
}
trap cleanup EXIT

rustup run "$toolchain" cargo build --release --locked --target "$architecture" --target-dir "$build_target" -p meridian-desktop
work=$(mktemp -d "$output/build.XXXXXXXX")
app="$work/Meridian Dev.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$build_target/$architecture/release/meridian-desktop" "$app/Contents/MacOS/meridian-desktop"
cp crates/meridian-desktop/assets/branding/meridian.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/"
dev_tool notices "$app/Contents/Resources/Notices"
source_after=$(dev_tool fingerprint)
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
  lock="$HOME/Applications/.meridian-dev-install.lock"
  if [[ -L "$lock" ]] || ! exec 8>> "$lock" || ! /usr/bin/lockf -s -t 0 8; then
    printf '%s\n' "Another Meridian Dev deployment holds $lock." >&2
    exit 1
  fi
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
