# Medusa branding source

The [manifest](manifest.json) binds this render to the original detailed SH171 mesh and records each packaged output. The checked-in gzip resource is the only mesh input. The camera was registered to the [original oblique plate](../../docs/meridian/walkthrough/assets/ships/SH171.png). The angle is fixed in the manifest, so regeneration does not require the original camera fit.

Check the frozen mesh and shipped icon hashes on any platform with Rust.

```sh
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- branding --verify
```

For byte comparison, use macOS 27.2.1 (26B131) on Apple silicon, Rust 1.99, Apple Clang 21.0.0, macOS `iconutil` and LLVM `llvm-rc` 23.1.7. The verified ImageMagick build is 7.1.2-38 Q16-HDRI (`2de4aad3f`, Apple Clang 21.0.0) with libpng 1.6.59 and macOS `/usr/lib/libz.1.dylib` (1.2.12). Substituting zlib-ng changes PNG bytes even when the pixels match. With the pinned tools installed, replay offline from the repository root. Pass a new output directory.

```sh
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- branding /tmp/verified-medusa-icons --llvm-rc "$(brew --prefix llvm)/bin/llvm-rc"
```

The tool checks the unpacked mesh hash, renders the solid hull at 1536 pixels square with depth and material detail, then resamples through the 1254-pixel reference to the 1024-pixel README image. It derives the 64-pixel window RGBA, Apple iconset and Windows executable resource from that image. It regenerates missing or damaged icons into the new directory and verifies the raw render and all four outputs before writing them. The shipped images sit in [desktop branding](../../crates/meridian-desktop/assets/branding).
