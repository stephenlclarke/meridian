# Mining navigation projection

This source rehearsal joins the original mining chart projection to the current station and flight UI. Compilation and native acceptance remain pending.

## Provider and displayed facts

`mining_navigation_bodies(&World, selected_system)` reads `World::mining_destination` and `World::mining_belt_snapshot`. No provider means an empty vector, including explicit legacy profiles whose core mining state is absent. No fallback catalogue marker, seeded asteroid or guessed location exists in this adapter.

In the current Avenor system, the provider yields 13 lightweight descriptors: its belt centre at `[4000, 0, 8000]` and all 12 real bodies, beginning at `[4000, 0, 7000]`. Positions come directly from World in the main station's local frame. Asteroid `(system, ordinal)` identities are copied unchanged. The centre uses `MINING_BELT_CUE_ORDINAL = u64::MAX` solely as a navigation descriptor; it is never an asteroid ID, physical hull or extraction target. No resource quantities, vertices, depletion state or work capability are copied into UI ownership. The chart uses the original field and rock numbers from the provider. Depleted rocks retain their chart addresses, but cannot be selected and no longer produce a flight cue.

Current-system distances are measured from the actual player position in the same coordinate frame, in world units. Browsing Avenor from another system displays only the genuine centre descriptor; its range is unavailable and local selection is refused. The remote origin cannot be subtracted from Avenor coordinates. System travel remains the ordinary admitted hyperspace route.

The Galactic Chart's scrollable facts identify supplied local destinations and their coordinate frame. Its existing Details control opens System Data. This does not place station-local metres/world units on a galactic light-year chart. System Data pages through the centre and rocks, marks the selected row, and displays its station-local XYZ cue. Pointer selection and semantic `NextBody`, `PreviousBody` and `BodyRoute` act on the same identity. Selection emits the existing `ReviewBodyRoute` intent only. It never moves the ship, engages autopilot, fires a tool, extracts cargo or changes a save.

The painted frame retains lightweight navigation descriptors for the selected system. Map input refuses if that list, identity, location, measured range or availability changed, even when the host mistakenly reused a stamp. Ordinary host session/revision checks remain required. The descriptors are presentation snapshots, not a second provider or persistent ledger.

## Station and flight integration

System Data uses M and N to move through local destinations. T or a click selects the displayed cue. The station screen re-reads the genuine provider before it accepts the selection. It uses the original body identity, station-local coordinates and current range.

After departure, the ordinary flight HUD shows the selected name, coordinates and range when no higher-priority message or lesson panel is open. The flight status panel also reads the current cue when ordinary notices are hidden. A foreign or unavailable body clears the displayed cue. A new commander or cold Continue creates a new station menu with no selected cue. Selection does not write a save, command the ship or grant mining authority.

## Validation to execute

The ten new tests exercise the actual provider: centre and all 12 identities/positions/ranges; missing provider and unsupported Renas; real hyperspace travel followed by remote inspection with no false local distance; pointer/keyboard selection and unchanged World bytes; changed provider location/availability/identity/removal with an unchanged stamp; newly available bodies against an older empty frame; keyboard paging through facts at the minimum playable size; actual save/Continue preserving navigation descriptors; and an earned G12 save that keeps the depleted original address while refusing a cue before and after Continue. Negative provider fixtures in the stale-frame test are explicitly UI fixtures and do not mutate core.

Host regressions also check the full selection confirmation at minimum width, save identity after selection, cue reset on cold Continue, and flight lesson guidance while the cue remains available in Flight Status. Run the focused tests and strict Clippy, then inspect the rendered Game HUD at supported sizes and high DPI. Qualify real body selection, the position/range cue during normal flight, absence after legacy Continue, no foreign-system cue, selection invalidation, and approach to the actual renderer/collision geometry. Mining equipment, work admission, resource costs, cargo conservation, depletion and durable continuation remain MC1/G3/Root's separate mechanics and qualification. No new preview or release is authorized by the existence of these source files.
