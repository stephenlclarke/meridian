# Medusa branding source

The [manifest](manifest.json) binds this render to the original detailed SH171 mesh and records each packaged output. The checked-in gzip resource is the only mesh input. The camera was registered to the [original oblique plate](../../docs/meridian/walkthrough/assets/ships/SH171.png). The angle is fixed in the manifest, so regeneration does not require the original camera fit.

For byte comparison, use macOS 27.2.1 on Apple silicon, CPython 3.14, NumPy 2.5.5, SciPy 1.18.1, Apple Clang 21.0.0, ImageMagick 7.1.2-38 Q16-HDRI, macOS `iconutil` and LLVM `llvm-rc` 23.1.7. With those tools installed, replay offline from the repository root. Pass a new output directory.

```sh
python3.14 -B assets/branding/render.py /tmp/verified-medusa-icons --llvm-rc "$(brew --prefix llvm)/bin/llvm-rc"
```

The tool checks the unpacked mesh hash, renders the solid hull at 1536 pixels square with depth and material detail, then resamples through the 1254-pixel reference to the 1024-pixel README image. It derives the 64-pixel window RGBA, Apple iconset and Windows executable resource from that image. It verifies the raw render and all four outputs before writing the destination. The shipped images sit in [desktop branding](../../crates/meridian-desktop/assets/branding).
