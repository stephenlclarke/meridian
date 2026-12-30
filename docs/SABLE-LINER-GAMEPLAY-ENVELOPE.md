# Sable Liner source shield

SH012 is the original Sable Liner. Meridian already carries its R3 catalogue
and specifications. The legacy revision `a11fe169` binds the approved
plum-gold SH012 design and metre coordinates. The detailed 2,308 vertices
and 4,496 triangles and native 132 vertices and 228 triangles retain the
original positions and winding. The native export matches the staged
resource and is within the 512-face limit. Controlled Meridian collision,
rendering and ordinary admission have their own qualification.

The shield contains every original triangle using 47 convex supports and
20 mm of spherical rounding. Corresponding pressure hull, drive and bridge
assemblies share local supports. The crescent uses ten detailed and eight
native supports along existing ring seams. Seam vertices are shared by
neighbouring supports. A single support across the crescent would close the
opening. The independent 12 m sweep from the open side retains at least
0.829 m of guarded clearance. A probe at original detailed rim vertex 194
provides the collision control.

The aligned SH028 sweep certifies at least 39.518 m of separation from the
original station triangles. The offset lip sweep begins with 0.979 m of
certified clearance, then the original native front vertex reaches the
strict interior of station face 482 halfway through the transition.

The fit audit brackets the directed exposed shield surface maximum within
1.340–1.592 m of detailed and 2.719–2.727 m of native. The first exposed
witness lies on the coarse native crescent, and the second is a detailed
pipe fitting omitted from native. The source comparison separately certifies
that detailed vertex 2251 is over 2.705 m from any native triangle. An
interior point of original native face 22 is over 2.022 m from the detailed
surface. Direct original-to-original distances include buried points, so
they measure a different quantity than exposed shield distance. Further
splitting cannot eliminate the need to contain those source points.

## Visual preparation

The packed visual keeps all 13,488 detailed corners in original triangle
order, with flat normals derived from the original winding and the
original plum-gold face colours, emissivity and UVs. The established
original patrol, strike and service-detail textures retain their exact
identities. The 1,240 deliberately untextured faces use the unsigned
`0xffffffff` marker. The raw visual and raw renderer qualification use
the original face colour for that marker.

## Qualification

SteveMBA regenerated the geometry and visual and measured both surfaces
from 07:19:54 to 07:20:12 UTC on 19 November 2026. The same Air checked the
exact contact and original-to-original witnesses from 07:22:52 to 07:22:54.
The immutable results are under `integration/sh012-sable-liner`.

```bash
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- early sh012 --check
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- aperture sh012
cargo test --locked -p meridian-core sable_liner::tests:: -- --nocapture
```

The three Rust regressions exercise seam coverage, the opening and native
station contact. The source work leaves the stock mass and inertia decision,
ordinary insertion and native drawing to their respective owners.

## Reproducing the surface measurements

With the packages in `tools/requirements-goshawk-surface-fit.txt` installed,
run the two original Air adapters from the repository root. The criteria
record binds both adapters and their original evidence archive.

```bash
audit_dir=$(mktemp -d)
cargo run --quiet --locked --release -p meridian-geometry --bin hull-measure -- --air sh012 > "$audit_dir/SURFACE-FIT.json"
cargo run --quiet --release --locked -p meridian-geometry --bin hull-measure -- --air sh012 --difference > "$audit_dir/ORIGINAL-DIFFERENCE.json"
cmp "$audit_dir/SURFACE-FIT.json" integration/sh012-sable-liner/SURFACE-FIT.json
cmp "$audit_dir/ORIGINAL-DIFFERENCE.json" integration/sh012-sable-liner/ORIGINAL-DIFFERENCE.json
```

## Station Showroom

The packed visual keeps all 13,488 detailed corners in original triangle
order, with flat normals derived from the original winding and the
original plum-gold face colours, emissivity and UVs. The established
original patrol, strike and service-detail textures retain their exact
identities. The 1,240 deliberately untextured faces use the unsigned
`0xffffffff` marker. The raw qualification uses the exact source face colour.
The Showroom applies the display finish during upload with the same colour-space
conversion as the textured faces. The three original maps still use repeating UVs. SH001 and all three Goshawk hulls retain
the strict textured-only decoder, with unknown layers and sentinel mutation
refused.

Open the station Showroom with 3 and search for Sable Liner. The selected hull
uses the original opaque pass and subtle shimmer from the same 47 source
supports. Compare keeps the current ship in its own pane. Selection and rotation
do not alter ownership, inventory or paid fitting. SH012 uses its own immutable
pass and visual key; the shared cache now supports up to two passes for each of
the four original hulls without reusing another hull's pass.

## Joined material-only rendering and display finishes

The renderer retains the original SH012 and SH019 visual bytes and material
indices. The shader recognises the SH012 `0xffffffff` and SH019 `3` no-map
markers. Each format still rejects the other format's marker. Both ships use
source RGB `[116, 191, 204]` for glazing and `[185, 235, 217]` for emitters.
SH012 has 984 glazing and 256 emitter faces. SH019 has 960 glazing and 256
emitter faces.

The Showroom upload applies the display finish to a copy of the visual
vertices. The separately pinned display RGB is `[100, 175, 188]` for glazing
and `[100, 150, 132]` for emitters. Face order, UVs, emissivity, alpha and the
two no-map markers retain their original values.

Set each output variable to a distinct, previously nonexistent absolute path.
Create the parent directory before running the tests. Each test creates its own
output directory. The cache checks compare both pane orders against independent
passes. The display cache also records the two display colours on the whole hull
from four viewpoints.

```bash
MERIDIAN_SH012_SH019_MATERIAL_DIR=/absolute/fresh/material-raw \
  cargo test --locked -p meridian-desktop metal_sable_gazelle_material_only_faces_exact_raw_rgb -- --ignored
MERIDIAN_SH012_SH019_STYLED_DIR=/absolute/fresh/material-display \
  cargo test --locked -p meridian-desktop metal_sable_gazelle_material_only_faces_exact_styled_rgb -- --ignored
MERIDIAN_SH012_SH019_CACHE_DIR=/absolute/fresh/raw-cache \
  cargo test --locked -p meridian-desktop metal_sable_gazelle_cache_orders -- --ignored
MERIDIAN_SH012_SH019_STYLED_CACHE_DIR=/absolute/fresh/material-cache \
  cargo test --locked -p meridian-desktop metal_sable_gazelle_styled_cache_orders -- --ignored
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- materials raw --evidence /absolute/fresh/material-raw
cargo run --locked --manifest-path tools/xtask/Cargo.toml -- materials styled --evidence /absolute/fresh/material-display \
  --cache-evidence /absolute/fresh/material-cache
```
