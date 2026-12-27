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

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
target=${CARGO_TARGET_DIR:-"$root/target"}
commit=$(git rev-parse HEAD)
source_status=$(git status --porcelain)
toolchain=$(python3 -c 'import tomllib; print(tomllib.load(open("rust-toolchain.toml", "rb"))["toolchain"]["channel"])')
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
revision=$commit
if [[ -n "$source_status" ]]; then
  revision="$revision (local changes)"
fi

architecture=aarch64-apple-darwin
rustup run "$toolchain" cargo build --release --locked --target "$architecture" --target-dir "$target" -p meridian-desktop
output="$target/meridian-dev"
mkdir -p "$output"
work=$(mktemp -d "$output/build.XXXXXXXX")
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
  rm -rf "$work"
}
trap cleanup EXIT

app="$work/Meridian Dev.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$target/$architecture/release/meridian-desktop" "$app/Contents/MacOS/meridian-desktop"
cp crates/meridian-desktop/assets/branding/meridian.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/"
if [[ "$(git rev-parse HEAD)" != "$commit" || "$(git status --porcelain)" != "$source_status" ]]; then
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
