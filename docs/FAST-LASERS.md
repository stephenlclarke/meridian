# Front laser and energy profiles

## Authored scope

This source adds paid front Beam firing, repeatable paid Pulse/Mining/Beam/Military custody, all five original laser profiles, four energy profiles, actual Basic Energy item storage/refitting, an energy equipment page and selected front firing/HUD labels. It is authored and unrun. It does not establish a qualified executable, playable release or full 1337 parity. Root owns composition with the accepted NPC source, physical mining, paid Scoops and the real XYZZY backend/UI; the previously qualified preview remains separate.

The [original source catalogue](FAST-LASERS-SOURCES.json) pins 26 complete frozen blobs from `a11fe16924d87d06021816f9037952afcbac08db`. The earlier frozen `b36f9b5` laser and `f192dd8` energy packets supply reference material, not an alternate World or save implementation. No live Elite checkout, original player profile or old standalone resource-history adapter is imported.

## Original profiles and paid custody

| Front profile | Damage | Interval at 60 Hz | Ordinary price | Displayed minimum technology |
| --- | ---: | ---: | ---: | ---: |
| Pulse | 15 | 18 ticks / 0.3 seconds | 1450 CR | 3 |
| Mining | 50 | 18 ticks / 0.3 seconds | 3300 CR | 6 |
| Beam | 15 | 6 ticks / 0.1 seconds | 4700 CR | 7 |
| Military | 23 | 6 ticks / 0.1 seconds | 16400 CR | 14 |
| Naval | 64 | 6 ticks / 0.1 seconds | No ordinary offer | No invented eligible berth |

All combat laser classes share range 6000, energy cost 1, heat cost 10, opening combat heat below 240 and opening energy above 1. Source technology is zero based; the table uses the displayed one based values. Mining work retains its stricter opening heat of at most 230 through the actual work producer. Each repeatable laser kind has maximum four owned examples including stored property, except Mining's maximum five. Naval has no zero-price shop alias. Military's real TL14 gate refuses at the current TL12/13 sites. A profile/reducer fixture does not prove Military or Naval acquisition.

The same ledger retains the actual born Pulse item `owner + 7` and Basic Energy item `owner + 5`, with standard-birth provenance and matching account fit bits. A purchase debits real credits, allocates its own paid item ID, stores the replaced same-slot item and records the real berth, world tick, account revision and purchase price. Storage/refitting never buys, replaces or duplicates the owned item. Prepared changes publish durable bytes before committing; a failed writer leaves the account, fitting and resource history unchanged.

| Energy profile | Recharge multiplier | Equipment units | Ordinary price | Displayed minimum technology | Owned prerequisite |
| --- | ---: | ---: | ---: | ---: | --- |
| Basic | 1 | 0 | Born property | Not sold | None |
| Extra | 2 | 2 | 7200 CR | 9 | Basic |
| Naval | 3 | 3 | 19600 CR | 17 | Extra |
| Elite | 4 | 4 | 13500 CR | 14 | Naval |

These profiles keep energy capacity 380. Recharge is 7, 14, 21 or 28 hundredths per physical tick. The equipment-unit projection includes fitted energy units and the real cargo expansion once. It does not claim unimplemented alien upgrades, other component families, other laser facings or all-hull fitting. Root must add the actual Scoops units to this same ledger/budget during the shared join.

## One resource journal and actual contacts

With a Mining Laser fitted to the selected front mount, press **W** to select
the weapon and hold **Space** to fire in combat. Press **W** again to return to
mining and contextual work. Both modes use the same fitted item, energy pool
and cooldown. Clear any automatic mining target before you fire.

The accepted NPC player's resource journal remains the only player-pool history. Its entries stay nine bytes: physical clock plus kind. Existing Berth/Pulse tags stay 0/1; new ordinary laser spends use tags 3 through 6. Mining work tags 32 through 43 are reserved for MC1's genuine sealed strokes and are not accepted by an empty or successful `None` adapter.

Energy fitting changes obtain physical clocks from the actual retained berth events and paid fitting ledger. They do not store an arbitrary opening pool, synthetic checkpoint or second resource journal. Replay starts at the actual fresh-command birth resources, orders berth reception before missile damage, NPC Pulse damage and player laser spends, advances the historically fitted recharge rate and compares exact final energy, heat, cooldown and shields. Every laser spend must match the historical fitted profile; all spends and genuine consumed missile emissions must reconcile with the shared combat counter. There is no history truncation.

At basic recharge, the first three six-tick Beam shots leave energy 37900, 37842 and 37784 hundredths. Six ticks after the third, cooldown is zero but energy is still 37826. After 28 consecutive shots heat is 1238 fifths. Six ticks later firing refuses at 1232; another 33 cooling ticks reach 1199 and permit a shot to 1249. Ready does not imply full energy. The original Pulse-only scalar checks remain where applicable; actual fast history uses exact shared replay and the real quiet-anchor discharge history.

The current World still chooses the first actual station, native NPC, projectile or practice contact. The caller supplies no ray, target, damage or accepted flag. Ordinary station receipts, NPC beam receipts and missile interceptions validate the historical owned item/profile. NPC receipts retain the actual weapon class, so equal-damage Pulse/Beam classes cannot substitute for one another during cold restore. NPC-owned firing remains the existing Pulse profile. Geometry, canonical native rays, original missile speed/lifetime and the ordinary 65,536-byte save-base limit remain unchanged. The separate [combat allowance](NPC-TRAFFIC.md#combat-saves) replaces the combined 128-contact limit. Growing candidates must fit the complete serialized envelope before publication.

Resource replay accepts the physical tick that destroyed the ship. A later
physical tick or berth cannot restore energy after destruction.

## Format and Root binding

The isolated writer uses a new private format16 content fingerprint. It is not the earlier draft16 layout and must not be overlaid with MC1's unadopted private16. Root selects one final combined format and profile policy. The literal accepted format15 header/fingerprint and old field layout remain a reader; its NPC beam records retain their known original Pulse class. Qualified4 through11 and13 readers keep their real absence semantics. Fast acquisition or energy refitting without resource-birth provenance refuses rather than inventing history. The format15 opening-layout fixture is a codec component test, not a claim to have executed or migrated a historical native save.

A format15 file near the whole-save limit can be readable but unable to publish a larger upgraded encoding. Failure must preserve its original file and current World. Root must validate retained real format15 saves and this boundary on the final composed source. Earlier private drafts12/14 and unrelated draft16 layouts receive no new reader promise.

The Root join must preserve its accepted shared replay helper/import corrections and original tests when applying this older-base delta. Join actual MC1 mining by its shared emission counter, paid item, physical/world tick, retained native contact and finite per-body stroke/depletion counts; add its work events to this same replay with the work-specific heat predicate. Bind actual Scoops custody, release and collection without ore/cargo aliases. No unchanged old whole-file overlay is an integration method.

The real `b6017a5` XYZZY transaction and retained UI packet are separate prerequisites for Naval/Elite activation. Root must retain its recorded explicit action, grant identity domain and account revisions when adding secret module events to this paid ledger. A zero-price purchase or descriptive flag is not grant authority. This source exposes the Naval/Elite effects but does not fabricate their acquisition, max-outfit action or secret-port service.

## Qualification criteria

New tests are authored and unrun. They cover real paid Beam bursts, heat refusal/cooling, exact energy debts and cold continuation; a genuine paid Beam native NPC contact and rejection of a same-damage Pulse receipt alias; Extra Energy payment, born-item preservation, same-slot refitting and actual Pulse recharge; failed durable publication; original catalogue/technology/refusal policy; repeatable ownership limits; mixed shared resource phases; nine-byte journal width; format15 opening/format13 absence; and energy/front UI separation with same-item durable publication. Military/Naval reducer vectors are labelled components and grant no equipment or gameplay receipt.

Root supplies one complete combined source review, then G1/Dell own locked all-target checks, the unchanged prior tests plus new cases, strict Clippy, Python/Markdown checks and release builds. No compiler, native or Sonar job was run by this author. Actual native acceptance must show earned purchase, visible fitting/readouts, repeated selected firing, storage/refitting, actual mining coupling, explicit secret provenance where activated and Save/Quit/cold Continue on the final binary. Exact committed-main Sonar, existing thresholds and actual coverage/duplication evidence remain required. Source formatting does not qualify gameplay or publication.
