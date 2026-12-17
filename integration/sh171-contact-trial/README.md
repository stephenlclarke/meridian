# SH171 World contact validation

This opt-in build starts one World-owned Medusa test actor, the stationary original SH025 observer and authenticated SH028 station. The base application rejects the Medusa validation flag. The opt-in route uses an internal profile without a store, commander identity, player hull, fleet population or trade context. The opening switch accepts exactly one case name. The host rejects mixed profile arguments before it can resolve a save directory.

The 512-face diagnostic geometry and signed containment reports retain both original source streams. The exact mesh is `NATIVE-STRUCTURE-SPANS.json`, SHA-256 `432e703c435b25ad13a6430a647c8c0d7995935d23c0cc469d202af579db2261`. The compact runtime fixture is `adapter-trial.bin`, SHA-256 `21ae0457d3d18e4c21eff22b6db48cad88127c81416e72f3e873592f2a00dfc9`. Its 70 rounded supports reproduce the structural spans, 12 convex crown sectors and 16 arc prisms. It contains the four contact rays and four crown paths from the separately replayed adapter trial. The authoring sources come from L337 revision `a11fe16924d87d06021816f9037952afcbac08db` and retain the provenance in the [frozen source receipt](../sh171-medusa/FROZEN-SOURCES.json).

## Build and run

```sh
cargo build --locked -p meridian-desktop --features medusa-contact-validation
target/debug/meridian-desktop --internal-medusa-contact-validation corner
```

Start paused. Use **.** for one World tick or **P** to run and pause. **W/S** changes the fixture speed along its fixed line and **Space** brakes. **B** switches only the validation actor's two published banks between 300 units each and depleted. This controlled bank change tests the shader independently of contact. **Q** closes without a save. The HUD holds each terminal outcome so the contact, tick, probe distance and banks remain visible. The visual uses the original detailed SH171 artwork and the existing grazing shimmer with its original maximum opacity.

| Case | Expected World result |
| --- | --- |
| `corner` | Rounded ray contact near 4.980 m. The original artwork lies 2.915 m beyond this boundary. The head-on point has no visible shield marker. |
| `carapace` | Rounded ray contact near 5.247 m. |
| `dot` | Rounded ray contact near 1.880 m, just ahead of the visible rear dot. |
| `gap` | Real rounded ray contact near 1.880 m. The sight line runs through black space between two visible dots. The head-on point has no visible shield marker. |
| `crown-sw`, `crown-nw`, `crown-se`, `crown-ne` | Probe clear through the original crown slab. |
| `dock`, `dock-offset` | Real SH028 entry conditions and swept station clearance accept the controlled crossing. |
| `dock-lip` | The swept SH028 contact test stops the actor before the entry plane. |
| `dock-outside` | Station sweep clears and the aperture gate refuses entry. |

On the probe cases the actor remains stationary. The fixed SH025 observer stays physically outside the enclosing hull radii. The separate optical camera lies on the pinned probe origin and has no simulated body. The probe advances with World ticks and the shared rounded-ray adapter. Docking uses the physical SH025 camera, moving Medusa actor and shared station and observer sweeps. Accepted entry belongs to the test approach and leaves the observer in Flight mode.

The paused scene requests an opening draw. If the surface temporarily cannot present, the next draw retries the current World frame before advancing again. During the retry, the diagnostic ignores Period and B to keep the tick and shield banks fixed. Press the key again after the frame appears. The retry waits while the window is occluded or has zero size. Resize and unocclude events request another draw.

For native qualification, open each fixture independently. Record the paused frame, one single-step frame, and the terminal HUD. Minimise or cover the paused window and restore it after a single step or bank change. Check that the HUD returns with the same tick and banks. At the corner and gap toggle banks and compare the same view. Check for slight grazing shimmer around the sides and the unchanged head-on pixels at the contact aim. Confirm visually that the aligned and offset approaches enter, the lip blocks, and the outside approach refuses. Quit normally and check a designated isolated directory remains empty. Verify a standard launch and the normal Showroom separately, including SH171 inspection and its exchange and PLUGH refusals.

## Replay checks

```sh
cargo test --locked -p meridian-core --features medusa-contact-validation --lib flight::goshawk_validation
cargo test --locked -p meridian-desktop --features medusa-contact-validation medusa
MERIDIAN_SH171_WORLD_EVIDENCE_DIR=/tmp/sh171-world-metal-evidence \
  cargo test --locked -p meridian-desktop --features medusa-contact-validation \
  metal_medusa_world_contact_frame_keeps_shimmer_grazing -- --ignored --nocapture
```

Use a new output directory for the Metal replay. The offscreen command measures the live World frame through the feature's renderer on Metal. The native qualification above remains a separate observation. The diagnostic trial grants no World admission for a commander or mission actor.
