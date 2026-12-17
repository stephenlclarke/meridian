# Paid asteroid work and ordinary ore

A paid Mining Laser releases finite ore at Avenor. The normal flight scene uses the original cargo body for ordinary ore. G12 retains the measured shard and intake assigned to that mission. [Mining and scoop controls](AUTOMATIC-MINING.md)

## Original mechanics and authored field

The frozen reference is L337 `a11fe16924d87d06021816f9037952afcbac08db`, tree `68fec574df12ddf74acb14747e0dd6839f478642`. [Source pins](ASTEROID-MINING-SOURCES.json) bind the exact MiningWorkTool, MiningLedger, AsteroidBeltDefinition, MiningFields, CargoScooping and Geometry blobs. [Paid equipment pins](MODULAR-EQUIPMENT-SOURCES.json) retain the actual fitting, price and resource facts. Only fixed-object Git reads were used; no human WIP, legacy program, player profile or original mesh was imported.

The genuine paid front Mining Laser costs 3,300 CR and requires TL 6. The existing modular/account owner retains its item, purchase, displaced Pulse and fit. Work uses its actual 50 damage, 6,000 range and 18 active-tick cadence, with opening heat at most 230, energy strictly above one, then one energy and ten heat spent from the existing ship pool. There is no invented speed-at-most-two gate, second wallet, free mining tool or Pulse producer alias.

Twelve immutable Avenor addresses map to original fields 4 through 6 and rocks 0 through 3. Their native unit sequence is `[1,5,10,15,20,25,30,35,40,45,50,1]`; original material mixing selects Alloys, Minerals and Gold for this source segment. Original chunk radius is `18*cube_root(units)` and energy is `100*cube_root(units)`. Canonical f64 roots fix the content fingerprint across platforms. Every accepted stroke removes 50 energy. Partial work releases zero units; the terminal hit releases the entire finite chunk to individually identified pending ore. The smallest chunk needs two strokes. Initial units equal remaining plus released units; released means pending ownership, never player cargo.

Placement remains a bounded **Meridian-authored station-frame segment**, centred at `(4000,0,8000)`, with the first rock at `(4000,0,7000)`. The old annulus X/Z offsets are halved so complete body envelopes clear the current celestial scene. Shared closed octahedra use original radius with authored shape factors X=1, Y=0.8, Z=1.2. This is not L337's complete sun-centred ring, presence generation or original asteroid visual asset. These limits remain explicit dependencies for full parity.

## Native contact and atomic admission

`World::mining_destination(system)` and `mining_belt_snapshot()` supply actual provider identities, world vertices, native units, remaining energy, pending ore and visible front contact. The UI may select descriptions but cannot supply a work target, ray, hit, damage or commodity. `ASTEROID_FACES` and those same vertices define ray, collision and renderer geometry. Exact native first-contact admission considers station, rocks, NPCs, projectiles, practice and celestial obstruction. Continuous player-hull collision uses the existing rotating/translated hull envelope against actual rock triangles. NPC movement and beam guards use the same source geometry; missile replay queries the source history before its physical step. Pulse and missiles stop at rocks without mining or minting ore.

A terminal tombstone removes the intact body from subsequent work rays and collision; its address and immutable geometry remain descriptive history. A retained step at the terminal command's world tick still sees the intact body because physical stepping precedes the command. Renderer composition must follow that same boundary: partial strokes may release zero ore, terminal bodies lose intact faces, and remaining energy must remain visible. The external handoff contains a concrete patch against G1's frozen `b38aa1b` renderer; it does not edit or replace that owner's packet.

`mining_tool_authority()` returns an opaque capability bound to genuine paid item, owner, hull, fit/account epoch, account revision, opening emission and the actual live World's weak scope. `request_mining` rechecks the real current fit. Another Continue, restore, refit, account change or emission cannot reuse it. Pause, stale tick, protected lessons/freight, transit, dead ship, bad geometry, blocked contact, resource admission, pending storage and save-proof capacity refuse before live mutation. No fallible operation follows the first assignment. Cargo, cash, fuel and account revision do not change on either partial or terminal work.

Every stroke retains owner, actual paid item/revision, world and physical clocks, shared emission, opening pose/speed, exact contact and native NPC/missile scene. The original one ship-resource journal uses the same nine-byte entries: clock plus tag `32+bodyOrdinal`. Pulse, mining and berth replay share the existing pool. Mining reserves a distinct emission on the existing counter; it does not fabricate a missile launch or ordinary incident. Historical paid fitting and prefix first contact are verified during save/load, including shared missile custody and source occlusion.

## Ordinary released ore

[Original cargo admission source](TRANSLATING-ORE-SOURCES.json) · [Original cargo damage source](ORE-BEAM-RESPONSE-SOURCES.json)

Terminal work reserves at most 256 pending fragments. Each fragment retains its asteroid address, original cargo unit, birth position and translation. An ordinary fragment uses the original six-vertex cargo surface. It becomes visible and selectable after a successful flight tick admits it into a clear scene. A blocked birth leaves the fragment pending. Docking or changing carrier context requires the live scene to admit it again.

A fitted Fuel Scoop can collect an admitted fragment once. Approach below and in front of the hull at less than 85 metres. The full hold refuses collection and preserves the fragment. The ordinary cargo ledger and fitted equipment determine intake and subsequent sale.

The first native surface struck by a fitted laser takes that weapon's damage. A terminal hit destroys the same fragment and creates no cargo or payment. Continue replays the paid laser, original surface, current visit and scene records. The G12 work contract retains its measured intake geometry and reserved original fragments.

## Persistence and execution boundary

The isolated writer uses private prototype **16**, appending the work/expiry ledger after the existing damage journal. Its fingerprint includes actual placement, vertices/faces, initial units/material/energy and work rules. Published versions 4 through 11 and 13 retain their explicit readers; the exact base 15 reader is preserved. Unsupported drafts 12 and 14 remain unsupported. Older formats retain an absent provider and zero work; Continue never invents a mining field. Each restore receives a fresh capability scope. The existing 64 KiB maximum is unchanged, and exact command/step size preflight includes new receipts before coupled arrival, fuel, market or resource publication.

Root owns the final combined schema and a separate development Profile namespace before any app execution. This source does not change Profile, Session, observer, renderer assets, dependencies, release metadata or any installed preview/profile. G3 owns serial composition of expanded energy equipment and rapid/burst journal events; retain the actual nine-byte shared journal and historical paid-event replay rather than adding another resource owner. G1 owns renderer/native qualification. Root owns independent review, execution scheduling, checks and protected integration.

Six pure component tests cover source literals, damage/release/grid/motion, exact range/absence, pending admission/expiry, malformed chronology/contact and native actor/step-prefix clearance. Nine World cases use actual public profitable trade, fuel/travel, paid fitting and physical pilot commands for partial/terminal work, resource debit, cold continuation, stale/cross-Continue/pause/failed-restore refusal, NoScoops/no-sale, paid store/refit, actual departure/return, Pulse obstruction/swept collision, celestial clearance, explicit v15 absence and original speed behavior. Internal geometry/negative/codec fixtures are labelled and do not establish positive paid gameplay. At that source checkpoint the cases had been authored and awaited their first run. The local Rust integration exercises paid ordinary intake, native ore contact and cold continuation using World commands.

## Historical source qualification

The [Fuel Scoops trace](FUEL-SCOOPS.md) now pins the original base 1,900 CR/TL4 catalogue, genuine paid utility fit, native manual/automatic pickup differences and real ore offer/actor/binding/collection chain. All 171 inspected ship TOMLs and retained activations supply no cargo nativeHull record; the reached cargo shape is Geometry's generic asteroid/cargo octahedron. That historical qualification held native collection until the reached cargo geometry could be bound to a live actor. The ordinary path above uses that original six-vertex cargo shape.

## Measured extraction at Avenor

Fit a targeting core, Mining Targeting Module, Mining Laser and Fuel Scoops. Leave twelve tonnes of hold space and enough fuel for Renas. At the Avenor main orbital, open Commander Details and press **M** to review the permit. **Enter** accepts and **B** returns to the board.

In Avenor space select field 5, rock 0. Its original yield is twenty tonnes of Minerals. Use the selected mining tool and collect the first twelve original fragments. The contract keeps these tonnes in protected custody. Ordinary market Minerals cannot complete it. Each scoop must enclose the whole fragment below and in front of the hull. Match its speed and steady the ship before intake.

Fly to Renas and enter the main orbital. Press **M** to review grading, then confirm. Each original tonne becomes one linked 1,000 kg product. Press **M** again to review delivery. Confirming delivery pays 890 CR and records the measured-extraction family trace. **U** at Avenor reviews an unpaid return. Leaving Avenor after extraction with originals still in space forfeits those reservations. Return surviving held property to Avenor.
