#!/usr/bin/env bash
# Source this after reading the repository pin. A login shell can put
# Homebrew ahead of rustup even when Cargo itself was started by rustup.
pin_mac_rust() {
  local compiler
  compiler=$(rustup which --toolchain "$1" rustc) || return 1
  unset BASH_ENV
  export RUSTUP_TOOLCHAIN="$1" RUSTC="$compiler"
  PATH="$(dirname "$compiler"):$PATH"
  export PATH
  if [[ "$(rustc -vV)" != "$(rustup run "$1" rustc -vV)" ]]; then
    printf '%s\n' 'Rust compiler does not match the repository pin.' >&2
    return 1
  fi
  printf 'Mac compiler %s at %s\n' "$(rustc --version)" "$RUSTC"
}
