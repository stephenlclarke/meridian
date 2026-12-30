# SH001 Mule renderer

The internal validation scene renders a World-owned SH001 actor. The desktop pairs its immutable geometry with the stationary observer after checking source identity, World scope, generation and tick. The ordinary Renas encounter uses a separate publication from the same World API. The development build passed controlled entry and station-lip contact on Metal. The protected-main integration has its own qualification. See [internal launch modes and results](MULE-VALIDATION-LAUNCH.md).

## First Renas sortie presentation

The ordinary desktop route consumes the current World publication on the first launch after the eight G02 freight deliveries at Renas. It adds the SH001 mesh and accepted shield envelope using the same chase or pilot camera as the player, station and ordinary traffic. The regular cockpit and HUD keep their normal paths. The internal validation route continues to use its stationary World observer for the whole scene.

The desktop drops absent or stale publications. World owns the encounter identity, placement, crew and lifetime. The accepted 34-piece envelope and subtle shield rendering use the existing GPU pass. The public-route desktop regression completes G02, flies from the real Renas berth and compares the ordinary player, station and traffic mesh bytes with the Mule present. Native review should start through the normal profile route, observe the identifiable Mule on that first sortie, and check lifecycle, the existing flight controls and HUD. The isolated validation coverage remains a separate check.

## Original visible hull

`visual.bin` encodes all 7,236 original detailed triangles, in original corner order, at exactly 40000/3411 metres per source unit followed by f32 encoding. It retains every per-face material colour, emissive flag, texture index and UV, with derived flat normals. `cargo run --locked --manifest-path tools/xtask/Cargo.toml -- early sh001 --check` reconstructs those fields from the authenticated resource. The detailed model is not replaced by its collision envelope.

Only the three diffuse RGBA maps named by this Mule resource are added. Their bytes come from immutable revision `a11fe16924d87d06021816f9037952afcbac08db`, authenticated by the original texture manifest. `VISUAL-PROVENANCE.json`, `TEXTURE-SOURCE.json` and the existing MIT notice retain their provenance. No other hull, texture set, live checkout or player data is imported. Base pixels remain unchanged; repeated UVs, filtered sampling and linear-light box mips preserve the authored maps. Their baked relief is not lit a second time. Material tint is applied in linear light; opaque materials remain opaque.

## Same rounded contact surface

The render input shares the collision presentation's complete immutable 34-piece support data. It must equal the authenticated `MuleHullSource` and revision. For each piece, a bounded incremental boundary builder uses only those original source points. It validates every original point against every outward facet, an interior anchor, closed oppositely oriented edge pairs and Euler closure. Work is capped at sixteen million point/facet visits per piece. Source coordinates are bounded to 64 metres and the entire upload to `2 * 5344 - 4 * 34` facets. This preparation runs once on the owning lane when a genuine Mule first needs the pass; no hull algorithm was executed by the author.

Let `H` be the constructed convex boundary, `c` its interior anchor, `rho` the smallest anchor-to-facet distance, `R` the largest original-point distance from `c`, and `s` the largest original-point outward facet slack plus the explicit arithmetic guard. Every boundary vertex is an original source point, so `H` lies in their convex support. All original points lie within the halfspaces of `H` expanded by `s`. Scaling `H` about `c` by `1 + s/rho` contains their expanded halfspace intersection. The resulting Hausdorff bound is `s * R / rho`. Preparation rejects bounds above ten micrometres. Tests independently compare every piece's original and boundary supports over 124 nonzero integer directions. This is a bounded source consistency certificate, not a change to the physical core or the unresolved exact-original geometry qualification.

The shader intersects the spherical 0.02-metre offset analytically: offset facet planes, finite edge cylinders and vertex spheres. The ball is not tessellated into a larger bubble or replaced with an ellipsoid. Adding the same ball preserves the boundary certificate. Position encoding is checked at no more than four micrometres per coordinate, adding at most seven micrometres of Euclidean vertex error. Normals come from the f64 facets, rather than unstable f32 cross products of tiny edges. The geometric representation therefore stays within seventeen micrometres of the source-rounded support before shader arithmetic. Ten-micrometre edge-seam tolerance and a 0.2-millimetre strict-interior refusal guard are explicit. Actual shader arithmetic, silhouette coverage and GPU acceptance remain unmeasured and require the owning tests; the CPU certificate is not a claim of GPU bit identity.

## One faint union boundary

The pass sends one fullscreen triangle for the union. Bounding boxes only reject rays; they never define the visible surface. It selects the nearest incoming analytic surface across all pieces, rejects a camera/near plane inside the envelope and discards a surface strictly inside any piece. It applies alpha once with premultiplied blending and existing opaque depth, without writing depth. Overlapping parts cannot accumulate separate translucent layers. An uncertified boundary disables shimmer and retains the original detailed solid; it does not choose another envelope.

Opacity is capped at 0.018, with fourth-power grazing fade, full close strength through 32 metres and squared fade to zero at 64 metres. A restrained 0.90-to-1.00 modulation uses the immutable simulation tick. The front bank applies at local `z >= 0`, rear otherwise. The snapshot fractions must match the source contract's 240.00-unit banks. Depletion hides shimmer without changing contact geometry. The controlled station and other actual scene primitives share the World observer frame rather than the normal chase offset; the observing pilot's own visible hull is omitted in this first-person view. The scenario observer is the frozen actual pilot pose, so the existing sky view stays coherent. The camera's actual view basis is inverted for rays, including f32 quaternion residual; the renderer never repairs a World pose or changes aiming.

Pipeline, texture and geometry allocations are lazy and retained for this one surface. There are no per-frame GPU allocations, readbacks, waits or diagnostic output. Facet/work bounds and invisible refusal do not demonstrate acceptable frame rate. Memory, first preparation cost, close-view GPU time and native appearance remain unobserved.

## Validation

The encoder tests check face order, material and UV encoding, original texture and notice identity, and rejection of a changed resource. Renderer tests cover source boundaries, tightness, camera views, opaque mips, shader parsing and uniform layout. A separate Metal test uses the production shader with a labelled cube to check overlap, alpha, occlusion and distance fade. The controlled World docking checks exercise the original Mule mesh and the actual station. Their timings measure CPU work. GPU frame rate remains unmeasured.

## Station Showroom

Select SH001 Mule in the station catalogue to inspect the original textured hull.
The read-only package contains all 7,236 detailed and 1,772 archived native faces.
It uses the flight model's 34-piece partition, 2 cm rounding and original scale of
40000/3411 metres per source unit. The Showroom displays the detailed artwork.
The original resource retains the native texture coordinates. Studio refuses
flight export for this read-only package. Its native mesh also exceeds the
512-face flight limit.

Run `cargo run --locked --manifest-path tools/xtask/Cargo.toml -- early sh001 --check` to reproduce the checked-in
package from the registered source. The desktop test
`stock_mule_preserves_the_original_flight_renderer_corners` compares every
station preview corner with the original flight renderer's vertex records.
