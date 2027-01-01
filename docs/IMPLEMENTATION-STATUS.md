# Implementation and validation status

The [mission manager](MISSION-MANAGER.md) reads the current objectives and completion records for eight campaigns, twelve contracts, five services and four lessons. It uses the existing mission desks for decisions. The tracking selection belongs to the current session. G02 saves each confirmed cargo transfer with the account and journal. G04, G05, G08 and G14 select an eligible handover when the passenger desk opens or resumes at a new berth.

The [commander save](WORLD-SAVE-CONTINUE.md) keeps mission progress in 33 independently bounded records. All eight campaigns share the same atomic save operation with the ship and account. G08, G09, G11 and G12 omit unused capture and work data. [Station patrols](NPC-TRAFFIC.md#station-defence) make repeated attack runs. Their combat records have a separate allowance. Local tests cover two Kites firing on three successive passes, a cold restart during the turn, more than 128 physical hits, further fire by both sides and a return to port. The G11 and warrant checks still cover invalid lengths and settlement after a full mission record.

The [fleet measurement commands](DEVELOPMENT.md#fleet-hull-measurements) use Rust for shared geometry and collision calculations. Rust runs the independent replays and checks 477 reports across 135 hulls. The Rust stream processor checks 156 source resources and reproduced all 533 recorded binary streams byte for byte. The [numerical summary](../tools/xtask/hull-results.json) records the checks by ship. The measured coverage stays separate. The local Apple M5 Pro comparison matched all 477 reports byte for byte against commit `122d1e174`, including 107 contact reports and both Eagle Cruiser measurements. These checks cover offline fleet tools. They do not establish flight or rendering performance.

The game, importers, release tools and CI no longer need a Python interpreter. The [source inventory test](../tools/xtask/src/quality/inventory.rs) rejects interpreter sources and build steps. Original filenames and hashes remain in historical records for independent verification.

Rust runs the five [source and asset checks](DEVELOPMENT.md#fleet-hull-measurements) for each of 91 ships. The tests still invoke the production commands for byte comparisons. The extra seam, tie and collision tests remain independent.

The [Mac development checks](DEVELOPMENT.md#local-macos-dev-builds) run workspace and tooling tests in parallel. The runner checks each gameplay and desktop test against its inventory. The checks preserve the standard Rust test profile and reuse measured numerical hull coverage only when the replay inputs match. Release qualification remains separate.

The flight layout uses the arrow keys for pitch and roll, comma and period for thrust, slash to brake and Space to fire or work. W selects the tool or weapon. Tab, F and T cycle scanner contacts, assistance and missile states. With no route or destination, J makes a checked 3 km local jump. [Flight controls](../README.md#in-flight) · [Local jump rules](WORLD-NAVIGATION.md#short-jump-within-a-system)

The [local-first CI commands](DEVELOPMENT.md#local-first-ci) run the MacBook checks and Linux X11 coverage from a committed checkout. Native Windows qualification remains on the Dell.

Main CI can reuse passing PR checks when the tested Git tree matches the merged tree and the original coverage artifact verifies. Sonar analyses the exact main commit. The [CI guide](DEVELOPMENT.md#local-first-ci) describes the fallback checks.

The [Convoy Watch charter inquiry](CHARTER-INQUIRY.md#convoy-watch) follows the three public archive references through physical survey, bench trial, station audit and clue closure. Each commander can retain this case alongside Glass Meridian through Continue.

## Local MCP inspection

The optional [MCP inspection session](MCP-INSPECTION.md) reads the presented ship
fit, station labels and mission journal, and captures the rendered window as a
PNG. It starts with its own temporary commander. The native Mac check read
Commander Details, captured the Metal frame and verified removal of the temporary
profile when the client closed the session.

## Fully fitted Medusa

At a station, open **Ctrl+Shift+X** and confirm **Activate / refit Medusa at maximum**. The preset fits the original SH171 with the Alien Warp Drive, Impulse Drive, shields, four Laser mounts, automatic targeting and a 60,000-tonne singularity hold. It fills the four auxiliary tanks and five pylons. The Equipment page separates fitted equipment, stored items and purchases. The Mac tests exercise station fitting, saved Laser fire from each mount and an actual off-axis pirate contact. The current stock scene supports one hunting pirate per system. See [Medusa alien systems](MEDUSA-ALIEN-SYSTEMS.md).

## Front Mining Laser combat control

Press **W** to switch between the fitted weapon and contextual tools. Hold
**Space** to use the selected mode. The same purchased Mining Laser can fire in
combat and mine asteroids. Clear any automatic mining target before you fire.

## Terminal resource replay

The save reducer now preserves destruction at the last physical tick and
refuses later recharge or docking. The source includes separate missile and
solar loss cases. Native validation for this change is pending.

## The Hollow Manifest trade lead

[Expeditions](EXPEDITIONS.md) connects all eight catalogues. A purchased single-use drive advances one galaxy. Ordinary market sales qualify the Narargan and Valrator offers, and two sales qualify Rakenor. Flight and station receipts record the C02 to C07 operations, fitted observations, cargo transfers, escort positions, choices, fees and clues. C01 and C08 retain their own desks.

The Mac core route tests use a scratch commander, ordinary sales and explicit XYZZY financing. They pilot the ship with flight input, select surfaces, dock, save and reopen both branches of each campaign. The desktop callback covers selecting a leg, cancelling and buying the drive, and restoring it from disk. These are automated tests. The original design walkthroughs also describe wider simulation features, such as optional response fleets and separate station populations. The current campaign uses grouped impacts, one local receiving port and mission-specific custody.

## SH039 Vulture Mk III source and blocked derived candidate

The archived Mk III native source contains 3,016 faces and the unchanged package is rejected by the 512-face limit. A separately identified 508-face original-point structural proposal passes the installed Studio export and all three opening and three solid controls. Independent measured surface bounds reveal a roughly 1.2 m maximum directed original-to-candidate visual difference and a certified archived native vertex more than 125 mm outside its rounded collision supports. The original remains preserved and the derived candidate is not admitted. Both support unions pass the fixed-yaw SH028 aligned crossing and retain the same original native lip-contact witness. No game execution or operative physical data is claimed. [Source and admission limits](VULTURE-MK3-GAMEPLAY-ENVELOPE.md)

## Mole Prospector source candidate

SH017 has its own original detailed Showroom, 83 local rounded collision pieces, independent SH028/tool-cradle fit and full source-surface evidence, and an adopted 116,421 kg engineering budget. The eight original detailed boring-head collars have their own bounded supports; the native candidate omits them and exceeds its exact face limit. Rust and native Metal execution, actual native collision, ordinary placement and acquisition remain pending. [SH017 evidence and acceptance](MOLE-PROSPECTOR-GAMEPLAY-ENVELOPE.md)

## Mole Miner source and Showroom

SH016 has its original slate-orange detailed preview, 203 source-local rounded supports and its own selected-model identity. The authored station solo and Compare checks retain exchange refusal and distinguish the Miner from the not-yet-registered SH017 Mole Prospector. Original geometry, stock engineering budget and native face-limit discrepancy remain separate from ordinary flight admission. Owned Rust and Metal execution remain pending. [SH016 source and Showroom](MOLE-MINER-GAMEPLAY-ENVELOPE.md)

The [C01 charter desk](CHARTER-INQUIRY.md) issues a free survey mandate at a main orbital station. Its flight computer admits a clear orbital site and renders the receiver assembly. The ship can measure each of three receiver faces for 12 uninterrupted seconds. Continue restores completed observations and resets partial exposure. Eleven Mac CPU tests passed, including a new commander flying to the fixture and measuring all three receivers. Strict core and desktop Clippy passed. The bench accepts manual repeater settings and latches them on the next physical reference pulse. Its flight regression covers two control inputs, a refused save, Continue and the resulting one-second output delay. The commander can arm a three-channel trial and measure each repeater over three full cycles. A Mac CPU flight regression rejected an incorrect offset, then retained a corrected and certified trial through Continue. At the issuing main station, the independent desk checks the original archive correspondences and the physical trial. Separate confirmation closes the inquiry and records one source clue. Foreground flight acceptance and receiving after loss of the host station remain open.

## Cedamar relief contribution

After entering the Cedamar port, open Commander details and press R to review the relief reserve offer. A confirmed donation costs 500 CR. The first donation earns the mutual-contribution family clue. A donation uses one retained contract record and requires a free contract slot. Donations and declines consume the current simulation hour. Back leaves the offer open. The [earned Cedamar arrival](../integration/g13-mutual-contribution/cedamar-arrival.meridian) is a separate playable save captured from the core corridor regression. Copy it to an empty test profile as `commander.meridian` to try either decision with 2,571.9 CR.

## Wayfarer Exchange

The Cevilis flight renderer accepts the original untextured faces on the SH029 tender and launch and the scaled SH058 recorder. The decoder checks the original asset hashes and rejects unknown texture layers. The [C06 convoy](EXPEDITIONS.md) uses a separate steering point on the Bison hull. A limit on steering error keeps the sight on the hull even at 640 × 360. Range, obstruction and contact checks still use the original geometry.

The chart includes Navidor, Enmadan, Enlirin, Cevilis and Enron. Pilots can select each leg of the original C08 itinerary. Every build verifies the four bundled Wayfarer packs and admits an eligible commander to Senn’s commission at Avenor. The earned Mac CPU test confirmed the Renas pickup, cold Continue, failed-writer rollback and one physical Navidor handover. The one-tonne induction sample draws from Renas’s own stock and pays no fee at reception. The three focused W01 tests and strict core/desktop Clippy passed on the same tree. The Enmadan workshop issues its one original cassette after Navidor receiving. Renas services it and records its return to its original owner. Enlirin can issue the custodian’s one-tonne vault key after that return. The loan persists through Continue. A separately authenticated original pack permits registration of the SH061 ark, its forty seed units, six crew and fuel escrow. At Enlirin the registered ark can enter the physical station frame after launch. Its original detailed mesh renders from the flight camera and its rounded source hull blocks player movement. The ark travels through Resaria under its own drive, berths for custodian fuel, and continues to Lareria. The pilot can return the original key and release the intact consignment at the receiving cradle. The Cevilis work area admits the disabled tender, its separate two-person launch and the original one-tonne recorder. A fitted scoop can collect the recorder, and the carrier can register the launch’s escort route at the Cevilis orbital. The escort route takes the launch through Verasel to Enmadan. At Enron the pilot services three physical modules, then chooses a charter at Avenor and obtains three signatures. Both policies pass the scratch journey through the audit, certification, one 7,600 CR payment and cold Continue. The Mac app also completed the inlet repair on Metal, displayed both charter options and settled a certified case. Cancelling preserved the file and a fresh process refused repeat payment. These checks used separate earned checkpoints. A continuous operator flight remains unverified. Laser fire can destroy the ark or the occupied launch. The pilot can register one separate reserve at Enlirin with the original key. Losing the reserve or both occupants of the Cevilis launch ends that route. [Pilot route](WAYFARER-INDUCTION-PORTS.md)

## Mission save and flight safeguards

Recorder observations require active local flight in Celalen. Spooling a jump suspends those observations. A failed save leaves the recorder outside and flight can continue. Clinic and seed consignments retain the physical clock of each berth and reserve room for their automatic outcomes.

Warrant encounters retain up to one hour of recorded local motion across the commander’s saved history. If the recording reaches its time or save-space limit, the current sighting ends and flight can continue. Earlier observations remain available to Continue.

## Dhole Haven resident after station loss

The native W04 replay fired 334 genuine pulse shots at Dhole Haven. The same resident remained registered through every nonfatal contact. At the fatal contact the resident's location became unobserved. The record identifies the original engineer, birth, visit, weapon emission and fatal physical tick. The contact and records survive a cold reload. Subsequent fire clears the destroyed station, and the original materials remain aboard without payment. This is a location and authority record. The source leaves the engineer's fate unknown. The separate successful station reception and its 940 CR payment retain their original acceptance on `b6733322`.

## W06 development convoy

The Mac core run on `a43df465` passed 880 tests. The owner's earned commander separated, physically rejoined and entered Navidor at tick 40,459. The lead and trail entered at 40,532 and 40,642. Each ship spent 75 fuel tenths and delivered its two original spares. The receiving account withheld the joint record until all three had docked.

The three focused convoy tests passed on `2dc199fc`. The player save was opened in a fresh World after the first deposit and again after the second. Both replays rebuilt the escort observer from the earned opening and real pilot inputs. An incomplete journal and a commander who had since departed were refused. Strict core all-targets Clippy and all 115 protected source checks passed. This provides a physical replay for development. Ordinary profile publication, paid board admission, verified C08 accreditation, trusted product entitlement and funded settlement remain open.

On `0672f139` four focused convoy tests passed. A lead carrier deposited its original two units at 8,255. The other ship suffered fatal solar exposure in Navidor at 10,062. The cold transport replay retained its exact pilot, cargo and terminal position and kept the lead's depot receipt. The flight uses the original system sun and the same cabin temperature calculation as the ordinary commander. The escort reports separation when either carrier is lost. Damage from hostile encounters and a native operator run remain open.

## Mamanar main orbital

A core regression flies an earned commander from Avenor through Navidor and Orvia to Mamanar, checks jump debits of 75, 89 and 74 tenths, docks at each main orbital and reopens the saved commander. A desktop chart regression covers destination selection. A second core regression flies from that main orbital to the separate Dhole Haven utility, checks physical entry and a cold relaunch from the utility, and rejects a missing remote berth record. The flight renderer loads the registered SH102 detailed shape. W04 carries four serialised materials in the actual hold. Two finite consignments feed two regulator sockets. Collect at Avenor, install at Dhole Haven, then confirm the engineer’s inspection separately. A three-leg route pays 940 CR. A core journey reopens the loaded and installed saves, settles once and retains its clue. Damage tests hit the source hull, confirm 10 energy per second from the first installed regulator and retain the destroyed station and original held materials after Continue. The original station has 5,000 energy and zero passive recharge. The paid W06 convoy requires its own entitlement and journey acceptance.

## Cedamar clinic corridor

The development chart admits individual stock-drive jumps between Lareria, Ilris, Cesarin, Vavetha, Celis, Cedamar and Celalen. A core regression follows the ordinary earned route from Renas, pays for two tanks and Fuel Scoops, flies each leg, docks through the physical port and reloads at every stop. The W02 repair desk lends two-tonne serialised scoop controllers for Celalen workshop service and original-owner return to Cedamar for 610 CR. The ordinary W01 clinic desk issues six finite samples at Cedamar. A separately confirmed Celalen reception pays 405 CR and records the first Cold-chain service clue. The W03 seed desk carries a numbered three-tonne lot from Custodian Lysa Verin at Celalen to Custodian Oren Hale at Cedamar. Acceptance pays 605 CR. [Pilot route](CEDAMAR-CLINIC-CORRIDOR.md)

## Original Glass Meridian campaign

All nine stages of [The Glass Meridian](GLASS-MERIDIAN.md) are available. Commanders who missed the one-time Mule can identify distinct ships in ordinary traffic. The simulator route starts with an eligible commander, accepts Venn’s commission, measures both clocks, recovers the recorder and standard, completes Sorel’s audit, repairs all three relays and escorts the clinic tender through the Lareria port. From the same Avenor return, each release choice leads to a separate archive action, one 4,800 CR payment and one clue after Continue. The desktop checks use station saves from this route. A continuous manual playthrough remains unverified.

## Defensive flight practice

The development branch adds the optional T03 course at Avenor main orbital. The commander reviews consent, flies four measured phases and returns for a separate debrief. The first successful reception earns the defensive flight family trace with zero cash. See the [flight instructions and qualification scope](DEFENSIVE-FLIGHT.md).

## Published Preview 12

Meridian `v0.12.0-preview.1` was published on 28 November 2026 at 04:10 UTC. Its annotated tag points to protected main `83ceae733d6e4f9cffc81c517fabb3eb7b39fba8`. All four public assets passed download verification. The Mac archive was compiled at the tagged commit. The Windows archive was compiled at `af8e64272e403d670d0a5f2f460ec07e4fc889ce`. Both revisions have Git tree `cc0d4d1caa4e69cc98db5498af91e834eb11e5e9`. All six exact-main CI jobs passed, including the Sonar quality gate. Sonar analysis `855e276d-b1f4-431a-9038-660dfd04b480` records the tagged commit as both revision and project version. [Release and checksums](https://github.com/stephenlclarke/meridian/releases/tag/v0.12.0-preview.1) · [Exact-main CI](https://github.com/stephenlclarke/meridian/actions/runs/46095731143)

| Environment | Verified scope |
| --- | --- |
| Final Mac archive | Fleet, Medusa and Hull Studio passed strict signature, notarisation ticket and Gatekeeper checks. Both games started on Metal with separate disposable profiles and exited normally. Studio validated its reference, exported it byte for byte and displayed a native nested Showroom frame. Final Fleet archive testing covered startup and exit. A full manual flight remains unverified on that archive. |
| Final Windows archive | On the locked Dell, both launchers saved and cold-reopened separate profiles. Studio passed offline reference export and headless browser Help checks. The game windows remained in graphics initialisation and the Studio helper returned HTTP 503. Native gameplay, interactive Fleet refit, in-game Continue and a Showroom frame remain unverified. |
| Earlier Linux visual run | Xvfb captures on `0eaf3fb8` showed the instrument footer, upper-right placement and fallback to the footer under target guidance. The later change at `af8e6427` affected one test assertion. |

The [SH018 Onager](ONAGER-GAMEPLAY-ENVELOPE.md) core envelope uses both original meshes. Its source fixtures cover open channels, solid contacts and an offset sweep across the SH028 station lip. The station Showroom loads a reproducible Studio package with those same 26 pieces. Ordinary flight admission remains open.

The current desktop uses the [number row and Control shortcuts](../README.md#controls) for missiles, training, saves and fullscreen. Earlier qualification entries record the keys used by their named builds.

The post-Preview 12 Aelavia candidate adds a TL17 Naval Energy Unit purchase at G01-S235. The [equipment ledger](EQUIPMENT-PLAYABLE.md#naval-energy-unit-at-aelavia) records the frozen source and the pilot acceptance flight. Native journey and platform checks are pending.

PR #232 merged the flyable Medusa, Hull Studio, 115 selectable Showroom models and bulk trading. The local Mac build at `78bb0eba` passed Developer ID, notarisation and Gatekeeper checks for all three apps. The Medusa flight test retained its original hull, speed and expanded hold after a cold restart. Native Windows reproduced all 288 hull measurements across 104 hull directories. [Player guide](PREVIEW-RELEASES.md#fleet-medusa-and-hull-studio)

The scanner development branch adds distance-ordered Tab selection and manual designation without a targeting computer. Basic targeting aligns the ship. Advanced targeting can fly a work approach. Fitted docking and work modules enable the corresponding automatic sequence. Mac CI passed for the signed local Scanner Preview at `53e2210a`. Its Metal playtest selected a released ore fragment, switched from manual to assisted control, and saved the collected Alloys. Linux and native Windows tests covered hand-flown mining, scooping, salvage and occupied-ship review. The combined main build passed all required platform, coverage and Sonar checks. [Scanner Preview 11](https://github.com/stephenlclarke/meridian/releases/tag/v0.11.0-preview.1) was published on 26 November 2026 and all four downloads were verified.

The [automatic work candidate](AUTOMATIC-WORK.md) uses the existing targets and fitted tools for approach, mining and salvage. Tab starts work with the required equipment. Delete clears the selection. Manual steering takes over while keeping the scanner mark. The target panel reports the current World operation. Dell passed the earned mining and cold Continue test at `200c0289`. The corrected earned salvage approach on Dell at `63fb125c` recovered all nine cargo units and preserved them through Continue. Combined native acceptance remains open.

In flight, **R** previews routes supported by the fitted navigation computer. Confirm a route to save it before using **J** to jump. **Y** reads the fitted energy system, charge, capacity and recharge rate. [Flight controls](EQUIPMENT-PLAYABLE.md#plot-a-route-in-flight)

Use **F** to cycle scanner assistance. With a targeting core fitted, orientation-only assistance faces the selected contact while the pilot controls speed, tools and docking. Native qualification is pending.

The equipment development branch adds **Shift+M** for rocks and ore and **Shift+V** for wrecks with recoverable cargo. Each shortcut requires its matching targeting module and a fitted core. [Equipment controls](EQUIPMENT-PLAYABLE.md#salvage-contact-selection)

The development save store explicitly unlocks on close. Dell Linux reproduced the cold-reopen failure during concurrent process startup and verified the fix while retaining exclusive access for a live owner.

The Fleet XYZZY development change issues an SH171 Medusa to the ordinary commander slot through the testing menu. It includes a five-position missile rack, an expanded 32 t hold, fitted systems, and a test issue tied to the berth and account revision that survives Continue. [Equipment and acceptance scope](EQUIPMENT-PLAYABLE.md#fleet-xyzzy-medusa)

## Measured Extraction

The G09 core journey flies both physical PELL approaches and returns both packages to Avenor for 880 CR and one clue. A second journey destroys PELL-02 and returns the surviving controller for zero. [Player instructions and earned saves](../integration/g09-identified-salvage/README.md)

Lerr lends a one-tonne programmer at Avenor for two original Renas feeder enclosures. Each requires 20 seconds of work and one later second of zero-flow verification. Return both receipts and the same tool to Avenor for 970 CR. [External isolation work](../integration/g11-external-isolation/README.md)

The G12 contract uses Avenor field 5, rock 0 and the Renas main orbital. A continuous core regression earned the equipment from market trades, mined the selected source, scooped all twelve original fragments, entered Renas, graded the inputs and delivered the products. Cold Continue retained the 890 CR payment and clue. Separate tests covered an unpaid permit return and a partial departure with one surviving tonne. The desktop Commander callback covered review, Back, grading and receiving on earned profiles. [Player instructions](ASTEROID-MINING.md#measured-extraction-at-avenor)

## Ordinary cockpit viewport

The desktop source uses the pilot’s position and projects the flight scene above the scanner. Tool sights follow the current mount and selected work equipment. Flight Help opens a status card with the latest notice and its placement control. Routine feedback defaults to the instrument footer. [Cockpit display and controls](COCKPIT-HUD.md#ordinary-flight-viewport)

## Independent laser fitting

Station Equipment supports paid purchases and stored-item refits for each of the four mounts on the issued Fleet Medusa. The Peregrine supports front fitting. The selected mount supplies the weapon identity, class, damage and cooldown. Reloading a commander retains mixed fits and stored guns. The default maximum outfit fits Alien Lasers. The earlier Fleet issue restores its owned Naval Lasers. [Station fitting and flight controls](FLEET-MEDUSA-LASERS.md)

## Ordinary hyperspace drive source candidate

The station Equipment screen exposes the born Basic drive and the two original paid upgrades. Their actual countdowns are 10, 5 and 1 second, and the existing station mass-lock thresholds are 600, 480 and 360. Purchases, refitting, saved pending jumps, historical completed legs and the explicit XYZZY top-grade grant use the same owned equipment ledger. The [equipment implementation and testing ledger](EQUIPMENT-PLAYABLE.md) reconciles remaining original grades and Medusa design constraints. Authored source and regression coverage await the owning compiler, whole-slice review, CI and native preview.

## Stock shield source candidate

The [seven shield grades](SHIELD-GRADES.md) use the source-defined bank capacities from 300 to 2,760 and unchanged recharge. Four successive shop grades are payable through the existing account; Advanced II retains its unavailable Elite-rank and PLUGH-only acquisition paths, and Elite remains acquisition-only with explicit maximum test access. A separate XYZZY grade selector exercises each real fit without cash, fuel or unrelated equipment changes. The wider bank codec, historical fit/damage replay, actual incoming hit, HUD and paid/refit/Continue regressions await owned execution; no native preview claim follows from authored source.

The [fuel storage source candidate](FUEL-STORAGE.md) implements four separately owned and paid physical units, up to three fitted normally on SH025, actual tank capacity and paid refuel, refusal to store occupied capacity, and an explicit four-tank XYZZY exception with current freight and trade custody guards. Gameplay replay, account/route persistence and native acceptance require owned validation.

The [solar fuel source candidate](SOLAR-FUEL-SCOOPS.md) adds the original near-sun collection rate using the actual fitted Fuel Scoops and real current tank, independent cabin heat and lethal overheat, exact account/flight continuation receipts, an explicit scoop-only test action, and actual cockpit status. Physical ore and cargo intake remain open. Authored tests require owned native validation.

## The Unwritten Route clue journal

The post-Preview-12 candidate adds an optional [Renas flight lesson](FLIGHT-RECEPTION.md) to completed G02 mission details. At `f432db49` all seven desktop flight lesson tests passed on native Windows. The new case completed seven partial handoffs and the eighth freight settlement, reopened the saved profile, accepted the Renas lesson, flew a measured local return and reopened the save for debrief. A final Continue retained both distinct clues and the same 1,450 CR balance. Interactive acceptance of this sequence remains open.

The [ordinary clue journal](../integration/unwritten-route/README.md) reads the existing first receipts for the implemented source families against the original 64-clue catalogue. Shift+J opens the journal. Later trail instructions and the paid Medusa path follow the original quest prerequisites.

## G03 Bonded Freight candidate

TOREN's board issues three original Machinery tonnes against a 75 CR bond. The workshop can receive one or all remaining tonnes. Each receipt persists. Only the final receipt pays the quoted fee, returns the bond and grants the family's first clue. The candidate covers Avenor, Renas and Lareria. Native cold acceptance and Windows validation are pending. [Player controls and source coverage](BONDED-FREIGHT.md)

## G01 sealed dispatch candidate

The [contract board](SEALED-DISPATCH.md) issues a one-tonne original at Avenor, Renas or Lareria. The destination officer checks the actual flown legs and current berth. The first successful delivery earns a journal clue. Issuance, delivery and abandonment each use the existing save-before-commit station transaction.

On Mac, the signed desktop at `d9ee5fa6` issued package 3 from a fresh Avenor profile. A new process restored the same held record. The stock ship spent 34 fuel units to Renas, where the receiving officer refused delivery, then 73 to Lareria. The Lareria handoff paid 500 CR once. A second cold restart showed 1,220 CR, an empty hold and one Sealed Dispatch Family Trace. On that source, Mac and Windows each passed five core cases, two desktop cases and strict workspace Clippy. The loss and abandonment cases were core tests.

The board initially kept row three selected when collection replaced the three offers with two contacts. At `72e8ba85`, the Windows regression selected package 3 and verified that the next frame highlighted the receiving officer and displayed the original record. The full three-case Windows desktop dispatch suite also passed on that revision. Both real cold subprocesses ran within the board journey test.

The signed Mac rehearsal at `d22632f2` passed five core and three desktop Dispatch tests and completed the ordinary journey from an empty test profile. A cold restart before travel retained the same original. The Renas receiver refused after physical entry and the wallet stayed at 720 CR. Physical entry at Lareria led to one 500 CR payment, one released tonne and one family trace. A third process confirmed the 1,220 CR balance and the single receipt after reopening the board. The signed executable ran directly within its staged app after LaunchServices refused the rehearsal launch. The combined Renas and Dispatch candidate still requires its own validation.

## Passenger cabins and original passage candidates

The [six paid passenger cabin layouts](PASSENGER-CABINS.md) use actual hold and equipment capacity. The original G04 finite pair requires separate current consent, two distinct private awake cabin reservations, physical Renas reception or Avenor cancellation, and durable settlement once. The source candidate includes focused core and desktop regressions but awaits owned compilation, review, hosted and native testing. General life-support damage remains open. The shared loss receipt covers carrier destruction.

[G05 Three-view Orbital Outlook](ORBITAL-OUTLOOK.md) uses its own passenger batch, two cabin reservations, ordered views of three Renas markers, and a physical Avenor care receipt. The source candidate handles unread and completed marker loss after laser hits, and closes passenger custody after fatal hull loss. Mac focused tests at `c7785fcc` passed the marker outcomes, laser receipt validation and fatal solar approach. The unpaid return regression passed at `f53bd93d`. Full native play and shared G05/G10 targeting need separate acceptance.

[G10 Consented orbital survey](CONSENTED-SURVEY.md) connects Avenor permission, three ordered Renas readings and the 730 CR Avenor reception. The Commander can cancel at Avenor. The earned journey test flies each approach with ordinary controls and cold-loads each complete reading.

[G14 Registered orbital evacuation](ORBITAL-EVACUATION.md) supports the four original Avenor residents, separate awake cabins, consent, paid Renas care, unpaid Avenor care and carrier loss. G1 qualified the paid journey and cold Continue on Apple M5 Pro Metal at `0cd28f63`. Protected integration is pending.

[G08 Consented custody rescue](../integration/g08-custody-rescue/README.md) adds two named Cedamar recoveries, separate consent and boarding, and reception of both survivors with their original emergency record at Celalen. Native application acceptance is pending.

## Medusa Showroom inspection

The empty stock reference exposes 40,712 kg in the Showroom. The MacBook Air replayed the original 14 finite distributions and passed all six source tests. The `5a924315` Mac desktop test also checked this stock mass and the ordinary Showroom purchase refusal. Final native verification of the ordinary inspection screen remains separate. Ordinary player acquisition, exchange and PLUGH fabrication remain unavailable.

SH171 is available for catalogue inspection with the original detailed artwork and seven materials. The archived native mesh has 76,228 faces and stays outside the 512-face flight gate. The source-bound shield uses 729 local supports and keeps the crown opening clear in its own geometry. The [Medusa inspection record](../integration/sh171-medusa/README.md) describes the measured bounds and the separate isolated flight preview. Ordinary acquisition and PLUGH fabrication remain open.

## Combined Showroom and Hull Studio source candidate

The ordinary station Showroom candidate has 146 selectable stock previews, with 122 authenticated schema-1 packages, eighteen schema-2 archives and six original stock models. The final fleet intake adds 78 authored stock packages from SH070 through SH170. The Showroom keeps the linked source identities, engineering readouts and inspection-only exchange rules. The combined source also restores the Studio launcher, including explicit inspection of schema-2 archives. Stock ship and station finishes are display-only; local authored material colours remain exact. Mac build `5a924315` passed 647 core unit tests, 382 desktop unit tests and 13 core integration tests; 20 desktop tests were ignored. The desktop tests checked all 31 schema-package previews on that 37-preview build. The MacBook Air's exact final 50-hull source packet at `e10ab45b` passed 259 Python tests and 107 focused Rust tests with 210 matching replay receipts. Final compiler checks and native presentation acceptance of the 115-preview registry remain separate.

The separate [Medusa player preview](../integration/sh171-medusa-preview/README.md) connects the active World hull identity to the original detailed flight rendering. The renderer retains the Peregrine model for ordinary players and existing traffic. It does not use the archived 729-piece inspection shield or reduced contact hull as flight artwork. On the signed Mac build `5a924315` (tree `61214e3e28f6b2830cfd5c71d52482e049f29ef3`), the Orchestrator saw the original Medusa in flight at 50.30/50.30. The isolated pilot fitted the cargo expansion, launched, saved and cold-restarted. The new process restored FLIGHT, 50.30 and the expanded 32 t hold. The 69-byte save remained byte-identical through both process exits and the ordinary decoder refused it. Core tests at that source passed the actual launch/return, rear-side save and fit-limit cases; native docking return and fit-limit refusal were not observed in that run. This evidence is not publication or full final-build acceptance.

The development build adds [Cheetah (SH082)](CHEETAH-SHIELD.md) to the station Showroom. Its 512-face native candidate retains the 24 measured original contacts, including the four service-well contacts lost in the earlier candidate.

The development build adds [Redtail Mk III (SH103)](REDTAIL-MK-III-INSPECTION.md) to the station Showroom. Its original 2,328-face detailed mesh and 140-face native mesh use the source calibration of one metre per unit.

[Besra (SH108)](BESRA-INSPECTION.md) now has a stock inspection package. The MBA reproduced all 2,200 original points. Native station rendering is pending.

The development build adds [Salamander Station (SH141)](SALAMANDER-STATION-INSPECTION.md) to stock inspection. The selected original has 416 native faces. Its two gate struts and axial passage passed the inspection controls.

The development build adds [Lion Bastion (SH156)](LION-BASTION-INSPECTION.md) to stock inspection. Its stock preview uses the original 4,072 detailed and 904 archived native faces.

The development build adds [Wolf Citadel (SH161)](WOLF-CITADEL-INSPECTION.md) to stock inspection. Its stock preview uses the original 2,052 detailed and 788 archived native faces.

The development build adds [Larvaal Probe (SH162)](LARVAAL-PROBE-INSPECTION.md) to stock inspection. Its stock preview uses the original 1,524 detailed and 596 archived native faces.

The development build adds [Toad Drug Factory (SH164)](TOAD-DRUG-FACTORY-INSPECTION.md) to stock inspection. Its stock preview uses the original 4,108 detailed and 940 archived native faces.

The [existing SH001 Mule flight model](MULE-RENDERER.md#station-showroom) is also available for station inspection with its original artwork and 34 support groups.

The [original catalogue inspection table](ORIGINAL-CATALOGUE-INSPECTIONS.md) records each registered model and its source geometry.

The [original station inspection table](ORIGINAL-STATION-INSPECTIONS.md) records the registered meshes for additional stations.

### Outstanding fleet inspection scope

The development source still excludes 14 entries from the final SH099–SH170 intake:

- SH112 Larvaal Warden, SH113 Larvaal Ravager, SH114 Larvaal Sentinel, SH115 Larvaal Lancer, SH116 Larvaal Broodlord, SH117 Larvaal Provoker, SH118 Larvaal Reaver, SH119 Larvaal Wraith, SH120 Larvaal Seeker, SH121 Larvaal Mender, SH122 Larvaal Harvester, SH123 Larvaal Sovereign, SH124 Larvaal Warship and SH125 Larvaal Drone: original finite-dry record is outstanding. SH123 also has unresolved engineering.

These are outstanding content requirements, not an admission or acquisition decision. No placeholder artwork is registered for them.

The opt-in World contact fixture replays the isolated 512-face trial with the original SH025 observer and SH028 station. See the [World contact validation record](../integration/sh171-contact-trial/README.md) for the controls and separate native observation criteria. The fixture uses an isolated profile and leaves the production admission rules in force.

## Station chart best-profit scan source candidate

The station Galaxy chart now offers a read-only P toggle for up to five positive, directly reachable trade estimates, with an explicit empty state. The scan uses current in-game stocks and quotes, unreserved cargo, wallet, fitted jump range and fuel. It adapts `Sources/EliteCore/ProfitScan.swift` from immutable Elite source `34790e313c0d6cf8be84fe74aaf8f2f228cd3b3f` to the admitted Meridian markets; unsupported markets and speculative multi-leg refuelling do not count. The toggle is session-local and local flight P remains pause. Authored core and desktop regressions cover finite trade bounds, reserved cargo, range/fuel exclusions, stable ranking, read-only saves and the chart input path. Compiler, CI and native qualification are pending.

The [trade-detail source candidate](../integration/followup-trade-detail/README.md) extends the existing live quote estimates with sale values for unreserved cargo, finite export quantities and unit ask/bid prices. In a route review, D opens per-leg allocations and estimated value. D, B or Enter closes details without installing the route. The underlying estimate and transaction authority are unchanged. The protected-source check passed; focused compiler and native interface checks await execution on the combined candidate.

The [atomic market quantity source candidate](../integration/followup-bulk-market/README.md) adds Market quantity controls in native units, with a review of unit price and total. Every requested unit stages the existing ordinary market receipt and account checks; all settle in a single prospective save or none do. The existing save format, finite markets, paid cabin mass and reserved cargo rules remain. Direct source and protected-source checks passed; focused platform and native Market tests await execution on the combined candidate.

## Generated desktop audio source candidate

The authored desktop integration routes generated launch and docking cues from actual mode transitions, front-laser sounds from accepted Pulse or Mining Laser discharges, and the original missile notification ping after an accepted missile launch. Ctrl+Shift+M toggles sound; Help displays availability. New/Continue primes without replay, and a missing device leaves gameplay active. Application suspension releases the audio device; resuming restores the mute preference without replaying accepted cues. No speech, kill, ECM, continuous cutter or EMP effects are claimed. Native device and Rust qualification remain pending.

## Goshawk Showroom preview

Preview 10 is published for macOS arm64 and Windows x64. It includes the Goshawk Explorer in the ordinary station Showroom. The signed and notarized app was extracted and checked against the local installation, including all 483 files. Earlier Mac gameplay checks covered the Showroom on the source used for this build. Packaging verification did not include a new graphical launch. [Preview guide](PREVIEW-RELEASES.md)

## Zebra source candidate

SH021 has its own Showroom model, 48 collision supports and a controlled station approach. Its original engineering record gives a dry mass of 60,108 kg. Its 744-face native mesh exceeds the 512-face limit. The development branch preserves the original mesh and its open freight trench. The previous Zebra revision passed the Mac, WSL2 and Windows checks recorded in PR 83. Ordinary acquisition and native mesh qualification remain open. [SH021 source and acceptance](ZEBRA-GAMEPLAY-ENVELOPE.md)

## Buffalo collision geometry

The SH013 candidate uses 57 rounded supports derived from the corrected 76 m original. Source checks on the MacBook Air measured at least 1.65 m of clearance along both interdrum routes and reproduced contact with the station lip. Owned Rust verification and player-facing presentation are pending.

The SH014 Buffalo Mk II source candidate retains 57 local supports and both original interdrum routes. The independent Air audit measured 2.211 m and 2.205 m of clearance and reproduced the original station lip contact. Three controlled core cases passed on Mac, WSL2 and native Windows on the earlier `9e3f304` source. The reconciled source awaits owned checks. Stock mass, ordinary placement and Showroom rendering remain open. [Buffalo Mk II source and evidence](BUFFALO-MK2-GAMEPLAY-ENVELOPE.md)

## Raven source candidate

SH015 Raven now has an original detailed Showroom source, 70 local rounded collision supports, original R3 contract and its adopted 57,064 kg dry engineering budget. Independent source certificates cover both input surfaces and the selected bilateral forebody and SH028 fit/contact witnesses. Rust, owned native Metal, exact native collision and ordinary placement/acquisition remain pending. This is not a published preview. [Raven source and acceptance evidence](RAVEN-GAMEPLAY-ENVELOPE.md)

## Mole Miner source envelope candidate

SH016 retains its 203 local rounded supports, tool aperture and collar grooves. The independent Air evidence records 39.731 m of clearance along the aligned SH028 approach and the offset lip contact. Three controlled core cases passed on Mac, WSL2 and native Windows at `0262e5d`; qualification of the reconciled source remains pending. Its original 1,100-face native mesh exceeds the 512-face exact-import limit. Stock runtime mass, ordinary placement and Showroom remain open. [Mole Miner source and evidence](MOLE-MINER-GAMEPLAY-ENVELOPE.md)

## Sable Liner source and Showroom

Meridian's SH012 Sable Liner Showroom source routes the original plum-gold detail with a 47-piece source-rounded shimmer. The raw visual keeps the original untextured face colours, maps and repeated UVs. The Showroom applies the display finish during upload. The Air passed the source check for all 13,488 corners. Selection, solo and Compare regressions are authored. Owned Rust and Metal qualification are pending, and stock mass remains unassigned. [SH012 source and Showroom](SABLE-LINER-GAMEPLAY-ENVELOPE.md)

## Gazelle Explorer source candidate

SH019 has its own original detailed Showroom, 37 rounded collision pieces including eight separate service-loop sectors, three independently certified open paths and direct metre calibration from the approved 304-face legacy native LOD. Original untextured glazing and emitter faces retain their material-only appearance. No registered SH019 mass, centre of mass or inertia was present in the frozen source. Rust and native Metal execution, Meridian exact native qualification and ordinary admission remain pending. [SH019 source and acceptance](GAZELLE-EXPLORER-GAMEPLAY-ENVELOPE.md)

## Commander startup and flight cockpit

Ordinary startup opens Commander details with the current ship, location and credits. A fresh commander starts at Avenor. A saved flight opens its summary and waits for Enter to resume. An unreadable slot opens recovery. On Mac, a fresh commander reached this screen without creating a save. An airborne commander stayed on the summary until Enter. Recovery preserved the original damaged and unsupported save bytes.

The desktop source clears the text area above the instruments in idle flight and in the idle docked exterior. Command feedback expires after four seconds in either view, including when paused. Requested details, review terms and action-specific confirmations remain accessible. For controls and station navigation, press H or ?. Active flight practice, jump countdowns and contact warnings remain visible. Mac qualification verified the clear docked view, four-second expiry and deliberate freight review. The installed Mac Preview 9 includes this HUD.

The Lion Citadel exterior now uses blue-grey plating, darker structural steel and amber light strips in the desktop source. Subtle face shading gives adjacent panels depth. The renderer applies this finish at load time to the original material assignments. Four short strips join the rim to the upper and lower crosspieces. On a CPU projection of the reported view, the strips cover all 184 sampled gaps and nine sightlines through the port stay clear. In the straight-on docked Mac view, all 208 formerly exposed background pixels show station material and all nine sightlines through the port remain clear.

## First Renas Mule encounter

A fresh commander delivered all eight G02 freight units at Renas, received 730 CR and the trusted clue, and saw the Mule on the next launch. Cold Continue restored the same SH001 identity and pose in the ordinary Mac cockpit. A regression using a genuine older v17 save verifies that a player already inside the encounter berth can move clear. World tests cover retirement and later launches. Close-range shimmer still needs visual confirmation. Preview 8 predates this encounter.

## Goshawk Explorer source candidate

The SH008 geometry and Showroom source target the original forest-silver Goshawk Explorer. A docked commander can select the original detailed preview and inspect the open wishbone and subtle rounded-envelope shimmer through the existing Showroom controls. On Mac, Compare showed both ships, a single-ship view showed the wishbone, and Exchange left the commander and cargo unchanged. Four core geometry and station tests passed on Mac, Linux and native Windows. Three offscreen Mac views passed temporal shimmer checks. All seven controlled World and station cases passed on Mac, Linux and native Windows. The 640×360 offscreen Showroom checks passed in solo and Compare views. GPU timing returned invalid counters. [Geometry and presentation scope](GOSHAWK-GAMEPLAY-ENVELOPE.md)

The SH009 Goshawk Mk II visual source packet encodes all 3,532 original detailed faces and their original appearance through the shared Showroom visual layout. Source-level Rust parity and mutation checks cover every corner record. The candidate registers SH009 with a distinct visual key. The Air reproduced the 73-piece shield fit, aligned station crossing and offset lip contact. The stock engineering model is 33,072 kg. The joined Rust, renderer and native Showroom checks are pending. [Mk II source geometry and visual](GOSHAWK-MK-II-SOURCE-GEOMETRY.md)

The chosen 69-piece Goshawk shield bridges the four measured service wells
and keeps the forebody channel open. A gameplay collision regression now
checks the original mouth centers and complete approaches for both aft body
wells and both left arm wells. Execution of that new regression is pending.
[Service-well decision](GOSHAWK-GAMEPLAY-ENVELOPE.md#full-surface-fit-evidence)

The controlled Goshawk actor now publishes the adopted 33,719 kg stock dry
mass, matched centre of mass and inertia tensor. The drive mechanism mass
includes both luminous recesses. The new World regression awaits owned
execution. Ordinary placement and gameplay docking remain open.
[Stock engineering](GOSHAWK-GAMEPLAY-ENVELOPE.md#adopted-stock-engineering)

## Crow Prototype source envelope

SH020 preserves the original 3,472-face detailed mesh and 952-face native mesh. Its 68 collision supports leave the fork open and define a controlled sweep against the SH028 station port. The native mesh exceeds the 512-face limit by 440 faces. Ordinary flight admission, stock Showroom inspection and runtime mass remain open. [Source geometry and clearance measurements](CROW-PROTOTYPE-GAMEPLAY-ENVELOPE.md)

## Stag Liner source envelope

SH035 preserves the two original pearl-teal meshes and uses 26 local supports. SteveMBA verified seven routes, eight structural overlaps and the original SH028 offset lip contact. The full fit bounds are 705 mm detailed and 3,038 mm native. The installed signed Hull Studio exported the exact definition with all 26 groups and seven routes passing. The per-hull Rust contact tests and Showroom qualification remain pending. [Stag Liner source and evidence](STAG-LINER-GAMEPLAY-ENVELOPE.md)

## Sable Liner source envelope candidate

SH012 preserves the original plum-gold detailed and native geometry and 47 local rounded supports, including the open crescent. The independent Air evidence records the opening clearance, aligned SH028 crossing, and offset lip contact; the packed visual retains all 13,488 original detailed corners. Controlled Rust contact and renderer qualification of the reconciled source remain pending. [Sable Liner source and evidence](SABLE-LINER-GAMEPLAY-ENVELOPE.md)

## Saker source envelope

The SH042 Saker source package preserves the original forest-ivory meshes and both frozen engineering records. SteveMBA verified seven routes, seven overlaps in both LODs and the offset contact with the original SH028 station lip. The full fit upper bounds are 448 mm detailed and 2,106 mm native. A detailed instrument housing absent from the native LOD accounts for the limiting native stand-off. The Rust contact tests and Showroom qualification are pending. [Saker source and evidence](SAKER-GAMEPLAY-ENVELOPE.md)

## Eagle Cruiser catalogue source

The nonflyable Eagle Cruiser package preserves the original detailed and 248-face navy-copper native meshes, plus both frozen engineering records. SteveMBA verified seven capital trench routes and five structural overlaps in both LODs. The audited fit upper bounds are 1,772 mm detailed and 5,377 mm native. The installed signed Hull Studio produced two byte-identical offline exports and passed all seven probes. The exact qualification evidence records the export and defines the focused Rust tests. [Eagle Cruiser source and evidence](EAGLE-CRUISER-SOURCE.md)

## Harpy Assault catalogue source

The Harpy Assault inspection package preserves the original sand-maroon detailed and native meshes and both frozen engineering records. The frozen runtime catalogue disables player flight and normal purchase. The original R3 design specifies player flight after blueprint fabrication. SteveMBA verified seven keel and shoulder routes and five structural overlaps in both original meshes. The audited fit upper bounds are 847 mm detailed and 1,642 mm native. [Harpy Assault source and evidence](HARPY-ASSAULT-SOURCE.md)

## Erne Corvette catalogue source

The Erne Corvette inspection package preserves both original ice-cobalt meshes and both frozen dry engineering records. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. SteveMBA verified the 23 supports and seven clearance routes. The installed signed Hull Studio accepted the package and passed all seven probes. [Erne Corvette source and evidence](ERNE-CORVETTE-SOURCE.md)

## Harpy Dropship catalogue source

The Harpy Dropship inspection package preserves both sand-maroon meshes and the frozen engineering records. The runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. SteveMBA verified 27 supports, seven clearance routes, and seven original joints. The installed signed Hull Studio accepted the package offline and passed all seven probes. [Harpy Dropship source and evidence](HARPY-DROPSHIP-SOURCE.md)

## Harpy Gunship catalogue source

The Harpy Gunship inspection package preserves both original sand-maroon meshes and the frozen engineering records. The runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. SteveMBA reproduced the fit and contact reports for 28 supports, seven inspection routes, and eight original joints. [Harpy Gunship source and evidence](HARPY-GUNSHIP-SOURCE.md)

## Lanner catalogue source

The Lanner package preserves the original plum-gold meshes and frozen relative coordinate scale. The 936-face archived native mesh remains separate from the 456-face creator-pinned candidate used in the signed offline artwork export. Both retain the 18 original parts. The source replay verifies 75 supports and seven routes across both arrangements. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Lanner source and evidence](LANNER-SOURCE.md)

## Hyena catalogue source

The Hyena package preserves the original sand-graphite meshes and frozen relative calibration. The signed offline artwork export uses the separate 504-face creator-pinned candidate. The 952-face original native mesh remains archived. Both contain the 26 original native parts. Source replay verifies seven routes across both arrangements. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Hyena source and evidence](HYENA-SOURCE.md)

## Yak catalogue source

The Yak package preserves the original sage-umber meshes and the frozen relative calibration. The 928-face native archive stays distinct from the 480-face candidate used in the signed artwork export. Both retain the 24 original native parts. Source replay verifies 162 supports and seven sweeps across both arrangements. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Yak source and evidence](YAK-SOURCE.md)

## Jackal catalogue source

The Jackal package preserves the original violet-pearl meshes and frozen relative calibration. The 940-face native archive stays distinct from the 492-face candidate used in the signed artwork export. Both retain the 25 original native parts. Source replay verifies 163 supports and seven sweeps across both arrangements. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Jackal source and evidence](JACKAL-SOURCE.md)

## Banteng catalogue source

The Banteng package preserves the original navy-copper meshes and frozen relative calibration. The signed artwork export uses the separately identified 484-face project-authored candidate. The original 1,332-face native archive retains all original wells. Source replay verifies the 85 local groups and both stacked-pod openings. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Banteng source and evidence](BANTENG-SOURCE.md)

## Caracal Scout catalogue source

The Caracal Scout package preserves the original navy-copper meshes and frozen relative calibration. The signed artwork export uses the separate 492-face project-authored candidate. The original 1,380-face native archive retains all original wells. Source replay verifies 89 local groups and both stacked-pod openings. The frozen runtime catalogue disables player flight and normal purchase. The original R3 contract specifies player flight after blueprint fabrication. [Caracal Scout source and evidence](CARACAL-SCOUT-SOURCE.md)

## Hobby Fighter catalogue source

Hobby Fighter retains both original metre meshes, with 4,620 detailed faces and 192 native faces. Signed Studio evidence covers the offline artwork. Independent source replay verifies 24 local support groups, seven guarded routes, and both wing joints and the canopy joint. [Hobby Fighter source and evidence](HOBBY-FIGHTER-SOURCE.md)

## Condor catalogue source

Condor retains its original 4,504-face detailed and 244-face native metre meshes. Signed Studio evidence covers the offline artwork. The collision model uses 26 local groups, including two overlapping parts per wing. Independent source verification retains all seven guarded routes and eight joints in both meshes. [Condor source and evidence](CONDOR-SOURCE.md)

## Aplomado Interceptor catalogue source

Aplomado Interceptor retains the original 2,340-face detailed and 120-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 23 local groups, seven guarded routes, and five joints in both source meshes. [Aplomado Interceptor source and evidence](APLOMADO-INTERCEPTOR-SOURCE.md)

## Falconet catalogue source

Falconet retains the original 3,108-face detailed and 184-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 25 local groups, seven guarded routes and seven joints in both source meshes. [Falconet source and evidence](FALCONET-SOURCE.md)

## Muskox catalogue source

Muskox retains the original 4,224-face detailed and 244-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 25 local groups, six joints and seven guarded routes, including four narrow bay clearances of 143–144 mm. [Muskox source and evidence](MUSKOX-SOURCE.md)

## Barbary catalogue source

Barbary retains the original 3,852-face detailed and 192-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 22 local groups, eight joints and seven guarded routes. [Barbary source and evidence](BARBARY-SOURCE.md)

## Wombat catalogue source

Wombat retains the original 3,544-face detailed and 1,024-face native meshes with exact relative calibration. A separately identified 496-face inspection candidate retains all seven exact guarded routes, including five through the rectangular frame and centre slit. Signed Studio evidence covers offline artwork. [Wombat source and evidence](WOMBAT-SOURCE.md)

## Saiga catalogue source

Saiga retains its original 5,776-face detailed and 1,720-face native meshes with the archived 20 m/unit calibration. Its separate 512-face appearance candidate preserves both collar holes. The bundled collision verifier retains all seven guarded routes using overlapping collar sectors. [Saiga source and evidence](SAIGA-SOURCE.md)

## Moose Clipper catalogue source

Moose Clipper retains the original 3,468-face detailed and 192-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 24 local supports, six joints and seven guarded routes, including the detailed/native stand-off witness. [Moose Clipper source and evidence](MOOSE-CLIPPER-SOURCE.md)

## Seriema Courier catalogue source

Seriema Courier retains its 1,656-face detailed and 608-face native visible meshes. The separately archived 512-face collision source has seven numerically verified guarded routes. The recorded creator run produced 464 faces. [Seriema Courier source and evidence](SERIEMA-COURIER-SOURCE.md)

## Arna Cutter catalogue source

Arna Cutter preserves the original 3,132-face detailed and 184-face native metre meshes. Signed Studio evidence covers offline artwork. Independent source replay verifies 27 groups, seven guarded routes, five overlapping joints and three flush deck contacts. [Arna Cutter source and evidence](ARNA-CUTTER-SOURCE.md)

## Vulture Raider catalogue source

Vulture Raider preserves the original 4,120-face detailed and 368-face native meshes in metres. Signed Studio evidence covers offline artwork. Independent source replay verifies 27 groups, seven guarded routes and nine overlapping joints. [Vulture Raider source and evidence](VULTURE-RAIDER-SOURCE.md)

## Rabbit Explorer catalogue source

Rabbit Explorer retains its original 2,648-face detailed and 888-face native artwork. The frozen creator recipe generated a separate 480-face inspection candidate. Signed Studio exports include four exterior probes. Independent source checks verify seven guarded routes, including the open bow. [Rabbit Explorer source and evidence](RABBIT-EXPLORER-SOURCE.md)

## Rhinoceros Trader catalogue source

Rhinoceros Trader preserves the original 700-face detailed and 388-face native meshes and their exact calibration. Signed Studio exports and independent checks cover seven inspection paths. [Rhinoceros Trader source and evidence](RHINOCEROS-TRADER-SOURCE.md)

## Badger catalogue source

Badger preserves the original 5,912-face detailed and 284-face native meshes in metres. Seven source checks verify guarded routes outside the collars. Both original meshes confirm that the forward pods occupy the collar centres. [Badger source and evidence](BADGER-SOURCE.md)

## Baza Fighter catalogue source

Baza Fighter preserves the original 2,340-face detailed and 152-face native meshes in metres. Signed Studio and independent source evidence cover seven guarded inspection routes. [Baza Fighter source and evidence](BAZA-FIGHTER-SOURCE.md)

## Baza Mk II catalogue source

Baza Mk II preserves the original 2,364-face detailed and 176-face native meshes in metres. Signed Studio and independent source evidence cover seven guarded inspection routes. [Baza Mk II source and evidence](BAZA-MK-II-SOURCE.md)

## Griffon catalogue source

Griffon retains both original visible meshes, with 1,644 detailed and 596 native faces. The separately archived 512-face collision artifact preserves seven guarded inspection routes. [Griffon source and evidence](GRIFFON-SOURCE.md)

## Griffon Mk II catalogue source

Griffon Mk II retains both original visible meshes, with 1,644 detailed and 596 native faces. The separate 380-face generated inspection candidate preserves seven guarded routes. [Griffon Mk II source and evidence](GRIFFON-MK-II-SOURCE.md)

## Griffon Spectre catalogue source

Griffon Spectre retains both original visible meshes, with 1,644 detailed and 596 native faces. Its separate 380-face generated inspection geometry preserves seven guarded routes. [Griffon Spectre source and evidence](GRIFFON-SPECTRE-SOURCE.md)

## Dzo catalogue source

Dzo preserves the original 9,228-face detailed and 416-face native meshes. Eight overlapping spans per collar tighten the inspection envelope and preserve seven guarded routes. [Dzo source and evidence](DZO-SOURCE.md)

## Dzo Mk II catalogue source

Dzo Mk II preserves the original 9,612-face detailed and 448-face native meshes. Eight overlapping spans per collar tighten the inspection envelope and preserve seven guarded routes. [Dzo Mk II source and evidence](DZO-MK-II-SOURCE.md)

## Hog catalogue source

Hog preserves the original 868-face detailed and 448-face native meshes with their original calibration. Exact source evidence verifies seven guarded routes across the stacked hull. [Hog source and evidence](HOG-SOURCE.md)

## Tamaraw catalogue source

Tamaraw preserves the original 3,864-face detailed and 212-face native artwork. Source checks verify seven guarded routes, eight shared overlaps and two flush rails present in the detailed mesh. [Tamaraw source and evidence](TAMARAW-SOURCE.md)

## Oryx Voyager catalogue source

Oryx Voyager preserves its original 4,620-face detailed and 200-face native meshes. Eight overlapping ring supports preserve two inner passages and all five exterior routes. [Oryx Voyager source and evidence](ORYX-VOYAGER-SOURCE.md)

## Carabao Freighter catalogue source

Carabao Freighter preserves the original 2,448-face detailed and 204-face native artwork. Six guarded lateral routes cross the gaps between cargo bays. [Carabao Freighter source and evidence](CARABAO-FREIGHTER-SOURCE.md)

## Carabao Highliner catalogue source

Carabao Highliner preserves its original 2,856-face detailed and 236-face native artwork. Both original meshes include the passenger spine and preserve seven guarded inspection routes. [Carabao Highliner source and evidence](CARABAO-HIGHLINER-SOURCE.md)

## Jaguar catalogue source

Jaguar preserves its original 5,820-face detailed and 432-face native artwork. Both original records keep Jaguar unavailable for player flight and purchase. Four nozzle contacts and 14 overlap witnesses reproduce in both meshes. [Jaguar source and evidence](JAGUAR-SOURCE.md)

## Hare Explorer catalogue source

Hare Explorer preserves its original 3,108-face detailed and 184-face native artwork. Both meshes retain the canopy and wing-mount overlaps. The detailed nozzles seat flush on the hull, and the original native mesh keeps those parts apart. [Hare Explorer source and evidence](HARE-EXPLORER-SOURCE.md)

## Llama catalogue source

Llama preserves its original 3,096-face detailed and 172-face native artwork. Both meshes preserve the nozzle and deck-rail contacts, plus the canopy and crossbeam overlaps with the cabin. [Llama source and evidence](LLAMA-SOURCE.md)

## Laggar catalogue source

Laggar preserves 3,108 detailed and 184 native original faces. Both meshes retain seven structural overlaps, including the canopy and outrigger assemblies, and preserve the original fin clearances. [Laggar source and evidence](LAGGAR-SOURCE.md)

## Alpaca catalogue source

Alpaca preserves 2,724 detailed and 908 native original faces. A separate, source-derived 508-face inspection candidate preserves the closed shield and ten measured original joins. [Alpaca source and evidence](ALPACA-SOURCE.md)

## Elk catalogue source

Elk preserves its original 1,584 detailed and 536 native faces. A separate 464-face inspection candidate retains all 14 parts and all nine measured original joins. [Elk source and evidence](ELK-SOURCE.md)

## Springbok Starliner catalogue source

Springbok Starliner preserves 2,672 detailed and 912 native original faces. A separate 504-face inspection candidate retains both caps, the open bow gap, and 12 measured original overlaps. [Springbok Starliner source and evidence](SPRINGBOK-STARLINER-SOURCE.md)

## Antelope catalogue source

Antelope preserves 2,672 detailed and 912 native original faces. A separate 504-face inspection candidate retains both caps, the open bow gap, and 14 measured original overlaps. [Antelope source and evidence](ANTELOPE-SOURCE.md)

## Gopher catalogue source

Gopher preserves its original 4,696 detailed and 212 native faces. Both meshes retain the roll frame, the bore assembly and nine measured joints. Four inspection routes pass through the frame openings. [Gopher source and evidence](GOPHER-SOURCE.md)

## Elephant catalogue source

Elephant preserves its original 4,368 detailed and 1,112 native faces. Its separate 512-face inspection candidate retains the shield shoulders, 19 exact original parts and all 22 measured original joins. [Elephant source and evidence](ELEPHANT-SOURCE.md)

## Aurochs catalogue source

Aurochs preserves its original 2,504 detailed and 720 native faces. Its separate 444-face inspection candidate preserves the staggered cargo capsules, 11 exact original parts and all 12 measured original overlaps. [Aurochs source and evidence](AUROCHS-SOURCE.md)

## Giraffe Liner catalogue source

Giraffe Liner preserves 3,492 detailed and 216 native faces, including both elevated galleries. Its evidence records the pressure-hull contacts in the detailed mesh and the gallery-strut separations in the native mesh. [Giraffe Liner source and evidence](GIRAFFE-LINER-SOURCE.md)

## Shikra catalogue source

Shikra preserves the original 5,396 detailed and 1,404 native faces. Its separate 512-face inspection candidate retains all 41 native parts and all 18 measured native overlaps, with clear routes between the diagonal spars. [Shikra source and evidence](SHIKRA-SOURCE.md)

## Shikra Interdictor catalogue source

Shikra Interdictor preserves its original 5,396 detailed and 1,404 native faces. A separate 512-face candidate retains all 41 native parts and 18 measured original overlaps. The seven clearance guards include a 359 mm lower bound in each diagonal-spar opening. [Shikra Interdictor source and evidence](SHIKRA-INTERDICTOR-SOURCE.md)

## Wisent catalogue source

Wisent preserves the original 2,600 detailed and 816 native faces. Its historical 488-face candidate retains 26 native parts and all 35 measured original overlaps. The seven guarded routes include the dock aperture and central freight-bay lane. [Wisent source and evidence](WISENT-SOURCE.md)

## Wisent Mk II catalogue source

Wisent Mk II preserves the original 2,600 detailed and 816 native faces. Its independent 488-face historical candidate retains 26 native parts and all 35 measured native overlaps. The dock aperture retains a 1,469 mm guarded lower bound. [Wisent Mk II source and evidence](WISENT-MK-II-SOURCE.md)

## Anoa catalogue source

Anoa preserves its original 6,720 detailed and 1,928 native faces. Its separate 512-face candidate retains all 34 native parts, the two closed collars, and all 40 measured native overlaps. [Anoa source and evidence](ANOA-SOURCE.md)

## Ox catalogue source

Ox preserves its original 688 detailed and 376 native faces. Both originals retain all 13 measured overlap pairs. Seven swept guards include the longitudinal service gap between the two freight decks. [Ox source and evidence](OX-SOURCE.md)

## Ox Mk II catalogue source

Ox Mk II preserves its own 688 detailed and 376 native faces. Both originals retain the same 13 measured overlap pairs. The seven guarded routes include the service gap between the original freight decks. [Ox Mk II source and evidence](OX-MK-II-SOURCE.md)

## Cavy Racer catalogue source

Cavy Racer preserves both original meshes at 3,084 detailed and 160 native faces. Both contain the same eight measured structural overlap pairs. Seven swept guards include the gap between the aft nozzles. [Cavy Racer source and evidence](CAVY-RACER-SOURCE.md)

## Goshawk Mk II Custom candidate

SH010 has its own original detailed preview, authenticated engineering record and 73 rounded collision supports. Independent source projection checks cover its open forward channel, both original station fit controls and a strict SH028 lip-contact witness. The Rust controlled World, core fit, shader and minimum Showroom regressions are authored and await the owned platform runs. No additional ordinary ship placement, acquisition or native acceptance follows from this source update. [SH010 geometry and acceptance criteria](GOSHAWK-MK-II-CUSTOM.md)

The SH010 review candidate additionally binds the inclusive 40.0 controlled speed, compiled source engineering values and retained complete surface audit thresholds. The three authored Metal fixtures now cover direct source RGB, minimum-size ordinary Compare and solo, and mixed-order GPU cache motion, with full-target isolated pixel checks. Actual Metal and platform execution remain pending.

## Internal Mule docking validation

Mac build `ffb7112` passed 702 Rust tests, 102 Python tests, strict Clippy, and the release build. In the native scene the aligned Mule crossed at tick 104 and the obstructed Mule stopped for station contact at tick 11. Linux and native Windows each passed 705 Rust tests including three observer tests, 102 Python tests, strict Clippy, and both release builds. One Metal fixture was excluded from the ordinary test counts on each platform. These results qualify the internal docking scene. At that checkpoint, ordinary encounters and player acquisition were still open. [Controls and test scope](MULE-VALIDATION-LAUNCH.md)

After PR 54 merged, the three hosted Rust checks, documentation and coverage-report generation passed on `9fb7783`. Sonar measured 72.8% new-code coverage against an 80% requirement and failed the new-code security rating. The analysis reported 31 unresolved findings. These results apply to the internal docking integration. [Main workflow](https://github.com/stephenlclarke/meridian/actions/runs/44397835463)

On `1cdac5e`, the Mac passed 703 workspace Rust tests and a separately selected offscreen Metal test. In the internal scene the Mule visibly crossed the station entrance and stopped at tick 104, generation 105. Normal quit exited zero. WSL Linux and native Windows each passed the same 703 workspace cases plus three observer cases. Each platform passed 122 Python tests, strict Clippy and locked release builds. The 23 registered Mule core tests include a new regression for a degenerate simplex and a tetrahedron containing the origin. The four approved local well exceptions remain specific to SH001. These results cover the internal scene. [PR 55 and hosted checks](https://github.com/stephenlclarke/meridian/pull/55)

The first section records the current delivered release. Earlier source-specific sections retain their original observations and limits; their historical pending states do not override the current checkpoint.

## Current importer main and method-reference correction

PR 52 merged at `22715d60604acc57ac6acad99e3be54a6085a618` on 18 November 2026 at 08:05:11 UTC. All six main CI jobs passed. Sonar analysis `f8a537d8-bfc3-4d91-a59a-f13f7129d286` uses that exact revision and project version; its quality gate passed, with one unresolved `rust:S1612` finding in the CLI subcommand parser. The candidate replaces the one closure with the same `OsStr::to_str` method reference. All existing code and test assertions otherwise remain unchanged. The changed-source designated compile, strict Clippy, 32 importer cases and actual CLI qualification are pending; the original current-main result and earlier failure evidence remain attributed to their exact sources. This does not change the published Preview 8.

## Rust reference importer qualification

Source `51b9a9e` corrects the redundant test closure found by strict Clippy on `f5acd97`. Each designated Mac, Linux and native Windows continuation passed strict Clippy first, then 32 importer cases, three observer cases, both release builds, actual CLI Unicode-path conversion, all five independent reference outputs, notice/producer verification, corrupt-reference refusal and the release consumer. The release consumer repeat is separate from the 35 fresh cases. The 628 byte-unchanged core, compatibility and desktop cases, 99 Python checks, 50 Markdown files and locked all-target check retain their explicit `f5acd97` attribution: 663 covered Rust cases per platform, not a fresh full 663-case run. Original Clippy failures remain retained. The current importer has no production GPU/window dependency, does not admit new ships and is not in Preview 8. PR 52 is integrated; the current exact-main outcome and remaining method-reference finding are recorded above.

## Published Preview 8 checkpoint

Preview 8 adds an owned EMP utility to the single World, with paid purchase/fit/store/grade transactions, a separate initially empty bank and electrical pool, exact 80-percent transfer, a 600-tick held charge and shared heat/cooldown cost. It queries the actual native SH025 collision scene and drains the facing shield then independent electrical reserve. It preserves fatal hull energy, actor identity, cargo and the one source crew member. Zero electrical power blocks engines/weapons, keeps physical coasting and recovers strictly after 1800 accepted physical ticks. No capsule, bounty or reward is fabricated.

Scope is self-defence against an actual recent native attacker. Every unqualified secondary NPC contact refuses the entire release. Live local disablement holds departure; civilian law and off-system disabled custody are not implemented. The original occupied Newt release requires a qualified installed kit that these actors do not own. Paid grades require a genuinely paid base; XYZZY may grant/refit a separate real base with zero charge.

[Preview 8 v0.8.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.8.0-preview.1) was published on 18 November 2026 at 07:26:13 UTC. Qualified compiled source is `2d5f4a57ae05db68ec7f233f9b695f3ecc4b2f75`; protected main is `bf31ab72f2e4845b8963219cf9e507da6da090de`. Both have tree `16391c8e179353703b32ddb8d65e69f361f51dcd`, with all 300 committed files and modes identical. Each owned Mac, Linux/WSL and genuine native Windows lane passed 400 core, two compatibility integration, 226 desktop and three explicit observer tests (631 top-level Rust), 99 Python tests and 49 Markdown checks, formatting, locked all-target checks, strict Clippy and locked release. Nested subprocess summaries are excluded. Windows used native Python separately from WSL. Its fresh x64 executable is unsigned; 21 imports resolve to inspected System32 libraries with the external signed Microsoft runtime. Windows game/GUI execution remains unobserved.

Final-head protected checks passed, followed by all six required exact-main checks. Exact-main Sonar analysis `9c90a63f-c48e-445b-9df8-b9d1308a83fd` binds revision and projectVersion to `bf31ab72f2e4845b8963219cf9e507da6da090de`, Previous version policy, zero unresolved findings, 98.8% new coverage, zero new duplication and 100% hotspot review. Earlier main `652b9c9` passed CI and the quality gate but retained three complexity findings, so publication stayed held. Independently reviewed helper extractions in flight, traffic motion and docked presentation produced the new qualified source; no test assertion, dependency, source asset or quality threshold was weakened. The earlier failures remain retained against their actual source.

The corrected `2d5f4a5` binary passed bounded native title/Help and modal-input blocking, ordinary 720 CR equipment/pylon checks without purchases, launch and ordinary flight. Two normal quits returned exit code 0. One cold Continue retained exact saved bytes and projections; 430 further unheld accepted ticks advanced position while speed 12.549999, orientation, items, account/cargo and other retained resources stayed consistent. Space was an input, not proof of a stopped ship. No EMP pulse or private held-input flag dump is claimed in this new run. The full earlier EMP journey below retains `5e3e98a` through the independently reviewed three-helper semantic inverse; it was not repeated or relabelled as new-binary execution.

All four actual anonymous downloads returned HTTP 200 with exact hashes. The Mac ZIP is 4,617,820 bytes, SHA-256 `55e5a6897a8486764d72159ed66010b71e7c4761865a439d48f8053f62c001f2`; Windows is 4,510,571 bytes, SHA-256 `a54073e6ba3aa5be67c7c74c536edc0e2593d061ebceb12f8a080ecc9966b02e`. All 474 Mac and 331 Windows logical files/modes matched; Windows has no bundled DLLs and its isolated save folder is empty. All 1,465 raw Mac ZIP entries, including 732 AppleDouble files and their segments, compressed streams and headers, were pinned separately from ditto's extracted payload. The actual public Mac app, game and launcher passed strict Developer ID checks, stapler validation and Gatekeeper assessment as Notarized Developer ID.

Apple accepted new EMP submission `e0b916de-abcd-4d2e-99b9-770fc41bdcc7`. G1 stapled a separate canonical copy, preserving all 453 original file bytes/modes and adding only `Contents/CodeResources`: 1,674 bytes, SHA-256 `647fe8759f461d70e3ae0197e31345136e19341dd5799fbd6f42334ba8b21dd8`. No older ticket was transferred, installed profile modified or new native run inferred. Notarization applies only to this qualified app; it grants no importer, fleet, memory or commercial-content acceptance.

Release ID `449647335` uses immutable annotated tag object `5f6c10aa67b35f5eface7a5e6e0078df18256ba1` pointing to protected main `bf31ab7`. The actual 16,317-byte publisher receipt, SHA-256 `cee41df160053e886c1142b75b9e7a59b767adc1b8545a67c2b5edec482567dd`, was saved and flushed before removing only managed v0.5 and its tag. Final remote collection retains v0.8/v0.7/v0.6. Earlier wrappers and raw failure/notary evidence remain preserved. [Preview instructions](PREVIEW-RELEASES.md) identify the public files, launchers and isolated save namespaces. Local publication reports remain outside the source repository.

### Earlier full EMP journey: original `5e3e98a` binary

Exact earlier source `5e3e98a41a2ce3edaf824fdc25b5b6f98253573d` also passed the 631 Rust, 99 Python and 49 Markdown checks per owning platform, formatting, locked checks, strict Clippy and release builds. Hosted PR unit/native-window coverage passed. Its earlier compiler, fixture, geometry and strict-lint failures retain their changed corrections. Windows MAX_PATH preflight failed before any project command; a shorter evidence-path correction preserved source and gates. These historical results are distinct from the corrected binary's qualification above.

The signed isolated `5e3e98a` Mac candidate passed native unfunded refusal, paid base purchase, store/refit and the first power/capacity/recharge grades on the same paid item 416112. Actual Save/Quit and one cold Continue retained grades 1/1/1, an empty 16-unit bank and 244.5 CR. Both shop processes exited zero. Funding came from a labelled headless public-command market/freight journey; an actual native 20.4 CR refuel is retained in the balance. A separate explicitly XYZZY-supported combat setup passed native early key-release cancellation, one pulse release and insufficient-bank refusal with no extra pulse, cash or cargo gain. Its precise victim-drain history is validated by the current World decoder; the public observer does not separately expose every private drain. Wall-clock holds are not exact native tick measurements. Base combat cold Continue retained one pulse; 141 accepted unheld ticks restored no charge and preserved paid ownership, cash and cargo. Both base processes exited zero. A fresh separately labelled XYZZY-supported upgraded encounter released two native pulses and disabled both player and the same live target. Actual W/Z/J attempts left speed zero, the ordinary pulse snapshot unchanged and travel refused. One cold Continue retained the exact disabled save. An unheld run advanced 2326 accepted World ticks, restored player and target electrical power and cleared the local travel hold without a third release, held charge, cash or cargo gain. The target remained alive with one crew member. This stationary setup does not establish moving coast or pinpoint the native 1800/1801 recovery boundary. An earlier long-hold encounter produced one pulse followed by an expired recent-attack-window refusal; it remains preserved separately. Help interruption during held U remains unobserved because the supported input adapter serialized the actions. Existing G1/Dell owners retain execution. Preview 8 carries this historical journey through reviewed semantic equivalence; the new bounded smoke is recorded separately above. [EMP guide and remaining acceptance](EMP.md) defines the exact scope.

## Earlier published Preview 7

[Preview 7 v0.7.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.7.0-preview.1) was published on 17 November at 22:54:55 UTC from main `a05c69e`, compiled `076639d`. It includes all five station Help cards, flight Help, cross-screen navigation guidance and explicit XYZZY testing. Mac, Linux and native Windows each passed 603 Rust tests, 99 Python tests and 48 Markdown checks, formatting, all-target checks, strict Clippy and locked release. The final two-file Markdown delta preserves all 281 other tracked files and modes, including game code, assets, dependencies, tests and coverage helpers.

All six exact-main CI jobs passed. Sonar analysis `1220b9ac-9afc-490d-8090-c33543d8b3c0` uses the exact main revision as projectVersion, Previous version policy, zero unresolved findings, 91.8% new coverage, zero new duplication and 100% hotspot review. All four anonymous public downloads returned HTTP 200 with exact hashes. The extracted 452-file Mac wrapper and 325-file Windows package matched their qualified payloads and modes; the Mac app, game and launcher retained Developer ID signatures. The annotated tag and source identities passed verification. The actual release receipt was saved and flushed before deleting only managed v0.4 and its tag; v0.7/v0.6/v0.5 remained at that publication. Original notices and unresolved acceptance evidence remain intact.

The new binary's bounded Mac run used two launches, two observed normal quits and one intentional cold Continue. Title/System Help blocked underlying actions; explicit confirmation activated CLARKE with once-only cash and the supported finite outfit. The genuine save decoded through the newly qualified public World library. The broader native five-card/flight/paid Food/repeated activation/fuel-toggle checks below remain `c98fc86` evidence through independently reviewed semantic equivalence. Native Windows gameplay, OS exit codes, precise tick freeze, full 36-action parity, Lareria docking/refill, leak cure, FPS/race and window/focus edges remain unaccepted. Signing is not notarization; the new Mac artifact was not submitted for notarization.

## Preview 7 source quality correction

The Help and XYZZY composition merged through PR 47 at `de7d6bb`. All six main CI jobs passed and exact-main Sonar passed its quality gate with 94.1% new coverage, but nine unresolved maintainability findings held publication. Source `076639d` addresses all nine with four helper extractions and five explicit test imports. Independent review reconstructed all four original production files and verified unchanged test bodies, assertions, save formats and native coverage boundaries.

The new Mac build passed 603 Rust tests, 99 Python tests, 48 Markdown checks, formatting, all-target checks, strict Clippy and locked release. All 283 tracked files stayed unchanged through qualification. A separately installed Developer ID signed Quality Preview passed title/System Help, blocked input behind Help, explicit XYZZY activation, normal quit and intentional cold Continue. The final real save decoded through the new qualified core and retained CLARKE, the once-only 1,000,000 CR grant, supported outfit and finite ammunition. Only this bounded native scope belongs to the new binary; the broader native journey below retains its original identity. Dell qualification, final-head coverage, protected integration, exact-main zero-issue Sonar and verified GitHub publication subsequently passed as recorded above.

## Context help and XYZZY: earlier complete native journey

Earlier compiled source `c98fc86` passed 603 top-level Rust tests: 378 core, two one-case compatibility integrations, 220 desktop and three explicit observer cases. All 94 Python tests, 48 Markdown files, formatting, all-target checks, strict Clippy and locked release passed. All 283 tracked source files stayed unchanged through qualification. Nested child-process summaries are not extra cases. Earlier compile and field-location/HUD assertion failures remain tied to their earlier source; corrections retained refusal, mutation and geometry coverage.

The installed Developer ID signed app is `/Users/sclarke/Applications/Meridian Help XYZZY Preview/Meridian Help XYZZY Preview.app`. It uses a new, separate `Meridian Help XYZZY Preview/saves-current-v17` profile. Root independently checked all 450 installed files and the strict signature before operating it with supported native controls. Title Help blocked new-game input. All five station cards showed their controls and cross-screen shortcuts. Hidden Galaxy query H survived a testing review, nested Help and cancellation. Normal saved bytes stayed unchanged before explicit testing activation.

Actual activation produced CLARKE, once-only 1,000,000 CR, a labelled supported outfit and finite nine-pylon ammunition. The selected Naval Laser displayed XYZZY grant provenance while the born Pulse Laser remained owned. Buying one tonne of Food for 22.6 CR and activating again retained 999,977.4 CR and that paid cargo. Fuel mode was explicitly switched to normal. Actual launch, flight Help for the Naval Laser, visually stable scene under modal controls and preservation of manual pause passed. Normal Save/Quit was observed by the supported app inventory becoming stopped; new-process Continue retained CLARKE, cash, cargo and fuel mode. No process exit code was captured. Immutable real save copies were decoded through the exact qualified public World library.

Independent native evidence and artifact audit passed for this bounded scope. Dell Linux and native Windows passed the same 603 Rust, 94 Python and 48 Markdown checks, formatting, all-target checks, strict Clippy and locked release, with all 283 source pins unchanged. Native Windows Python 3.12.14 is separate from WSL Python 3.15.2. Root verified all 130 retained raw files and test/release binary hashes. Windows GUI gameplay remains unobserved. The earlier source was integrated through PR 47; its main CI and Sonar gate passed but nine findings held publication. PR 48 then corrected those findings and Preview 7 was published as recorded above. The hosted native smoke passed its four rendered phases, semantic save inspection and normal quit after the title-guard correction. Its coverage checker then failed on removed scale/queue source markers. The changed checker requires positive hits at both actual OS scale reads, the App viewport and the HUD queue write; offline checks against retained native LCOV and zero-hit refusal regressions passed. Earlier failures remain retained; final-head hosted coverage passed before PR 48 merged. No unchanged retry is authorized. Native precise tick measurement, compact resizing/minimize/focus-loss, actual Lareria docking/refill, FPS/race/leak resolution, notarization and full legacy XYZZY parity are not established by these checks.

## Lareria navigation provider source

The candidate from joined `48cdcabf` admits the original Lareria G01-S091 main orbital as one additional destination and ordinary service site. Its 9.931291094314 LY leg from Avenor costs 99 fuel units and requires the paid navigation range. Actual physical berthing enables the original charged refill. Filling from 31 to 130 costs 198 credit tenths and supports the return. Exact original market and equipment rows are imported for the selected site. The previous source's minimum 172 fuel for a route between only Avenor and Renas is retained as the reason a third evidenced provider was needed.

The existing SH028 mesh, physics, port, per-leg grade/debit journal, V17-only boundary, account and profile custody are preserved. The new public journey and desktop refusal cases are authored. Thirty-three Python importer cases pass. Exact Mac source e1cc86b passed 351 core, two literal old-format refusal integrations, 199 desktop and three observer tests (555 Rust), 94 Python checks, 47 Markdown checks, formatting, locked all-target compilation, strict Clippy and release build. Native Lareria acceptance remains pending; its live purchase review was cancelled before this help improvement. Prior completed navigation UI qualification retains its own source identity.

## Following navigation and custody: qualified bounded candidate

Compiled source `991fd913b2322a9df2c0835fd1085284b750a081`, tree `48beee8dfc27e1185533721ea5db4f45d876d7c0`, combines reviewed navigation and destroyed-trader custody. All three owning platforms passed 348 core, two literal V15/V16 refusal integration cases, 198 desktop and three explicit observer tests: 551 top-level Rust cases each, 94 Python tests, 47 Markdown checks, formatting, locked all-target checks, strict Clippy and locked release builds. Four controlled-output Python smoke-verifier cases per Dell platform are separate. Nested subprocess summaries are not additional tests.

The signed isolated Mac app visibly refused the literal V16 file and retained its exact bytes. An explicitly headless public-command-earned V17 setup then supported a native 3000 CR Intermediate Navigation purchase: paid item 112016, balance 55145 tenths. Native store/refit retained that same item and paid provenance, changed effective reach 14 to 9 to 14 LY, and charged nothing further. The Basic module description is 7 LY; the SH025 effective floor is 9. Actual fuel was 96 tenths, so the chart showed 9.6 LY. New-process Continue retained the complete equipment and navigation ledger. There is no backward-compatibility requirement.

A separate public-core setup prepared four nonfatal missile impacts and preserved a paid final round. The supported native final shot used paid item 12018 from purchase 3 (1800 tenths), projectile ordinal 4/emission 5, launch tick 1277 and fatal impact tick 1464. The terminal manifest binds Trader serial 1, SH025, Food quantity 9, paid tick 480 and destruction tick 1464/local 1463 to that exact projectile and native endpoint `(1830.564965445787, 0, 7208.086897698335)`. The retained destroyed pose is `(1878.950720966209, 0, 7253.427181093972)`. Cash and cargo remained zero. Incidental physical hull contact stopped the player; a visible retained hull is not a surviving actor. Save/Quit exited the old process; new process 58097 continued the paused tick-2091 checkpoint with the entire 45974-byte public decoded projection unchanged.

G1 independently decoded the raw saves and recorded process/binary identity; Root operated documented supported computer-use controls and recorded the actual inline UI evidence. G2 independently audited both bounded acceptances. Funding, piloting and four earlier impacts remain explicitly headless setup, not native earning or full combat-journey acceptance. No pod, physical pickup, sale or bounty is introduced. The candidate's source review, owned qualification, native observations and acceptance audit are separate from protected integration and publication, which remain open.

Desktop services remain Avenor and Renas. Minimum cumulative fuel for a service route including a leg beyond 9 LY is 172 against tank capacity 130; a playable paid-range journey remains open. The candidate reads/writes V17 only and preserves literal V15/V16 fixtures as refusal evidence. Preview 6 below retains its exact V16 compiled identity and independent release path.

## Earlier Preview 6 paid mining and equipment qualification

Compiled source `a1ee1358c4f8bdb91dad2e6c4d0e299b00c63ab3`, tree `6685f513d6b25ac5ee0bad021a69673cad9e76c5`, passed owned Mac qualification: 337 core tests, one captured-v15 integration test and 196 desktop tests (534 workspace cases), 94 Python tests, 46 Markdown checks, formatting, all-target checks, strict Clippy and locked release build. Dell Linux and native Windows additionally ran three explicit observer cases, giving 537 Rust cases each. All five hosted head checks passed. The historical compiler, fixture and resource-replay failures remain retained evidence; they are not current failures of this candidate.

The signed installed internal Mac app passed a bounded supported-CUA journey. G1 staged an explicitly labelled headless-earned funding checkpoint in its isolated empty profile; Root operated documented native computer-use controls while G1 independently decoded saves and audited process identity. Actual purchases fitted Mining Laser item 112016 for 33000 tenths and Fuel Scoops item 112017 for 19000 tenths. Cash ended at 33145 tenths with empty cargo.

Ordinary launch, thrust, braking and yaw established real front contact with rock 0. A 50 ms Z press reduced work from 100 to 50 without extraction; the next stroke after a cold Continue exhausted the rock and produced exactly one pending Alloys quantity 1, fragment 0. Its release clocks were world 48672 and physical 43567. The original paid items, cash, cargo and work persisted across two actual process replacements: 77770 to 19129 for partial work, then 19129 exited before explicit supported reopening as 19910 for terminal work. The final pending position advanced by exactly five physical ticks; source identity, quantity and release clocks remained unchanged. The utility capability epoch rotates on load by design. No duplicate ore or income was created.

Screenshots and native input are recorded in Root's supported-CUA conversation; the durable operator report and independent raw save/process checkpoints are retained in coordination evidence. The setup does not prove player-earned funding or a new-player journey. Physical pickup and sale remain unavailable pending eligible original ore geometry; source depletion and pending ore do not grant cargo. The HUD's generic help still labels Z as front Pulse despite the actual fitted Mining Laser; this presentation limitation does not change the saved fitted weapon.

Both internal platform archives are available. Mac extraction verified the existing Developer ID signed app without rebuilding or re-signing. Windows extraction and Vulkan backend initialization passed, but interactive Windows title/input/quit remain unobserved. At that earlier internal-delivery checkpoint, Apple accepted one fresh notarization upload; subsequent status queries returned HTTP401 after seven In Progress responses. The account owner reported no outstanding agreements, and the final decision and stapling were then unconfirmed. These historical observations do not describe the new, completed Preview 8 EMP submission above. Notarization is separate from internal preview delivery.

Protected PR integration, exact committed-main CI/Sonar and verified GitHub publication were still open at this earlier source checkpoint. Later Preview 6 delivery retains its corrected compiled identity. Subsequent V17-only navigation and destroyed-trader custody candidates are separate from that Preview 6 evidence. Development has no backward-compatibility requirement. The history below retains earlier exact-source results and failures rather than assigning them to this candidate.

## Destroyed trader custody: component history and current boundary

The isolated custody component `c922fe9` used PR 44 head `a1ee1358` as its base and passed the owning Dell Linux and native Windows runs with 541 Rust cases. Its staged fatal actor transition and save validation bind the paid manifest to the same typed laser or missile event, ordered by existing NPC resource replay. That historical component checked a generated qualified V15 layout and V16 continuation. Those reader guarantees are not part of the current V17-only composition. The current missile case instead compares the complete preserved mining snapshot and retains all manifest, traffic, cash, repeated cold-save and departure assertions. Literal V15/V16 files remain refusal evidence.

The earlier Dell trace on `1e8e3b7` confirmed that a later-visit ordinary missile was counted against a closed practice sortie. Launch, flight steps, laser publication and save validation now count only live missiles from that practice attempt's own sortie. The current combined source retains all four custody cases, including current-format cold Continue with a live later-visit missile before the fatal fitted Beam contact. The composed source subsequently passed the three-platform 551-case qualification and bounded native final-missile/cold acceptance described above. Physical cargo issuance still requires eligible original geometry and a bound actor producer. See the [wreck manifest guide](WRECK-MANIFEST.md).

## Actual main 80a0b16 coverage failure and changed adapter correction

PR 40 merged as `80a0b16b2eff84fbd8a71b1a5fa1e081767f208f`, tree `4076fa71a2e948ec1fb6fd11417818dddcf98224`. All five final-head checks and all five pre-Sonar main jobs passed. Exact-version/revision Sonar analysis `4929046e-890e-4400-94dd-34cae914106d` reported zero open source findings and 0.0 percent duplication, but its gate failed on 77.9 percent new-code coverage against the unchanged 80 percent threshold. Previous version is `a43e8b9`, with no ignored condition. Its failed set is frozen before this change: 77 coverable lines, 60 covered and seventeen uncovered. The earlier independent 204/223 result remains valid for the original a43 set; it does not override this newer gate failure.

The new Mac and Windows v0.6 candidates passed owner and independent artifact/source checks but remain immutable, held and unpublished. No tag, upload, retention deletion or unchanged retry followed the failed gate. Mac Developer ID signing verifies; notarization remains blocked by the Apple required agreement. Windows remains unsigned, with a separately verified Microsoft runtime and no native interactive gameplay acceptance.

Author `bf9d963` adds a production-used App presentation preparation/result router and a production-used HUD preparation/submission boundary. Five new tests cover actual menu and HUD frames, notice precedence, inactive frames, real builder-error routing exactly once, World/disk conservation, actual winit physical-to-logical scale conversion, exact submitted vertex bytes, lazy text viewport selection and one empty submission after clearing a zero viewport. The real event-loop failure callback, window query and GPU queue write remain production boundaries; CPU callbacks do not establish GPU or native gameplay acceptance. All previous test bodies, the complete Renderer draw body, downstream App scene ordering, core, resources, dependencies and quality gates remain unchanged.

The exact correction `d38284e` passed all five hosted checks. Each owned Mac, Linux and native Windows run passed all 477 top-level Rust cases (293 core, 181 desktop and three explicit observer cases), 88 Python tests, 40 Markdown files, format, all-target checks, strict Clippy and a fresh locked release build. The current Developer ID app rendered title, System and Trading, returned to the HUD and exited with code zero on Apple M5 Pro Metal. Its ordinary new commander and save were confined to the fresh isolated slot. The older flight/combat/cold Continue was not repeated.

Fresh current-source LCOV measured **71 of 77 (92.21%)** and **204 of 223 (91.48%)** against the two unchanged original sets. Four native desktop boundaries and two core caller errors remain uncovered in the 77-line set. The earlier 223-line set retains seven native rows, eight NPC contact/choose/facing rows and four peer-history guards uncovered. Fresh counts of 190 actual NPC calls and successful returns, 517 helper entries and 447 player queries support at least 120 NPC player queries. Unknown or mismatched rows receive no credit. These line measurements are separate from the next exact committed-main Sonar gate; no updated release or full visual/gameplay parity is claimed.

## Current 4e5afab qualification after the quality failure

Compiled source `4e5afab7896faeef2620120b890e1a4c94c4738c`, tree `acfc3891db6088e435778cebb3340e8b2507e9c2`, passed the final combined source review and all three owned platform qualifications. Each passed 293 core, 176 desktop and three explicit observer tests: 472 top-level Rust cases, including all twelve new cases; 88 Python tests, 40 Markdown files, formatting, all-target checks, strict Clippy and fresh locked release builds. Root verified exact source and retained artifacts. Short Mac gates completed before Root process observation and remain labelled delayed; the Dell after-START audit observed the actual Linux unit and native Windows wrapper/Cargo, without inventing a Windows unit observation. Native Windows used its real win32 Python interpreter.

The current Developer ID signed Mac app ran on Apple M5 Pro Metal in a fresh empty isolated slot. Actual title, ordinary New Commander, System and Trading frames, Back/HUD and normal Escape close were observed. Exit was zero and the normal quit wrote the genuine 2735-byte save only in that slot. Root retained four original PNGs, four AX snapshots and eight raw CUA call identities; G1 independently viewed Trading and HUD. There was no Continue, purchase, launch, flight or repeated whole combat journey, no post-exit AX/rebind and no real-player profile change. The older `bd506f9` journey retains its own binary identity and scoped equivalence proof.

All five hosted checks passed on exact `4e5afab`. Independent current qualification and bounded native evidence review cleared the retained artifacts. Initial conservative remeasurement of the original failed 223-line set gives 191 covered and 32 uncovered (85.6502 percent), versus the original 158 covered/65 uncovered. That report remains immutable. The independent equivalent-operation audit verifies thirteen moved query rows against actual NPC call, successful return and shared-helper LCOV counts: 190 successful NPC calls, 517 total helper entries and 447 player queries, with at most one query per helper invocation, establish at least 120 actual NPC player queries. This adds thirteen source-equivalent query rows, giving **204 of the original 223 covered (91.4798 percent)** and nineteen uncovered. All eight original NPC contact/choose/facing rows remain uncovered; helper or practice hits do not establish those paths. Desktop coverage is 41 of its original 48 rows, with seven actual window/GPU boundary rows uncovered; four peer-history guard rows also remain uncovered. Unknown or missing mappings count as uncovered. This is equivalent-operation line coverage of the unchanged original set, separate from Sonar's rolling new-code measurement and branch coverage.

The earlier `a43e8b9` zero-source-issue but failed 70.9-percent coverage/6.4-percent duplication result and its complete original baseline are retained below. Current-source coverage evidence does not itself establish the future committed-main quality gate, duplication result or publication. Final exact-head checks, protected integration, exact-40-SHA Sonar with Previous version/no ignored conditions/zero open source findings and unchanged thresholds, then newly bound verified archives/downloads remain required. The older 8b/a43 candidates stay immutable and unpublished; notarization, memory/performance, full 1337 parity and expanded mission/fleet acceptance remain open.

## Actual main a43e8b9 quality failure

PR 39 merged as `a43e8b9afe15d975f10a146ab2fda3175ecac88c`, tree `57d811ad8e4a3783d971276e36b8687b3196bcce`. All five Rust/documentation/coverage jobs passed. Exact-version/revision Sonar analysis `a8a561b2-415b-4843-96b8-6aaeac02917a` confirmed **zero open source findings**, clearing the prior twenty. Its actual gate still failed: 70.9 percent new-code coverage against 80 percent and 6.4 percent duplication against 3 percent, with Previous version baseline `8b81a77` and no ignored condition.

The original failed coverage set is frozen: 223 coverable lines, 158 covered and 65 uncovered. The extracted App docked-frame helper has 26 uncovered new lines and renderer HUD upload has 22. Core has seventeen uncovered lines across the extracted replay/validation blocks; a nineteen-line NPC missile replay block duplicates the existing missile-persistence replay block. The correction must exercise actual missing behavior and remove real shared duplication while preserving guards, native geometry, resources, error ordering and all existing assertions. Future coverage must recheck this original set, counting unmapped lines as uncovered; a changed Previous version baseline alone does not establish a fix. No threshold, exclusion, suppression or assertion changes are permitted.

The joined correction extracts the actual App menu-frame and HUD vertex preparation boundaries for CPU tests while retaining lazy production window queries and the actual GPU queue write. Seven desktop tests cover active/inactive and invalid viewports, actual frame and build-error results, World/disk conservation, text/Retina/fractional dimensions and clearing reused buffers. A shared private missile helper performs only station-first/player-second native queries; both callers retain their original choose/facing expressions, error boundaries, tie order and later contacts. Five core tests exercise native query geometry/eligibility/errors and genuine public-history negative restore cases for NPC scene clocks, live peer missiles and accepted incidents.

The first joined `c2fef85` hosted attempt failed its Rust jobs. The Ubuntu run passed all 293 core tests, then 175 desktop tests passed and the new menu-frame conservation test failed because it read `commander.meridian` before any explicit Save. New commander creation deliberately does not create a save file. The correction adds only a real Profile Save before taking the test's World and disk-byte baseline; every frame, World and disk equality assertion remains unchanged. No production behavior, save chronology, fallback or file fabrication changes. Failed raw logs remain retained.

At initial correction authoring, all twelve new tests were **UNRUN**. The combined expected qualification was 293 core plus 176 desktop plus three explicit observer cases: 472 top-level Rust tests, 88 Python tests and 40 Markdown files, with formatting, all-target checks, strict Clippy and fresh releases. The completed current qualification is recorded above. Existing assertions and qualified save readers, resource/identity guards, native geometry, 128-proof and 64 KiB limits remain unchanged.

Original desktop window/GPU boundary rows and NPC-specific replay rows receive no coverage credit from helper-only or alternate-caller hits. Unknown mappings and missing DA lines count as uncovered; the original 223-line denominator remains. Meaningful focused coverage aims for 90 percent, and the unchanged actual gate still requires at least 80 percent coverage, at most 3 percent duplication and zero open source findings on exact committed main. The qualified `b06cb87` passes and current signed Mac title smoke remain exact earlier evidence. Newly source-bound `a43e8b9` candidate archives stay held and must not be relabelled as a later correction. No public release, notarization or full 1337 parity acceptance is claimed.

## NPC source-quality correction after main 8b81a77

PR 38 integrated at `8b81a774df46f4a05f6bd4dd294c643378bfb765`, tree `cadcbe60729e4faff46394d653ff7f517bf3145c`, with the six reviewed documentation-only changes against qualified executable source `bd506f9`. All six hosted jobs passed. Exact-version/revision Sonar analysis `2df1e9e3-b375-4991-bf85-9831f678d19d` returned gate OK, 93.7586 percent new coverage (4342 measured lines, 271 uncovered), Previous version baseline `07f1678` and no ignored condition. It also reported **20 new open critical source findings**: fourteen wildcard imports and six cognitive-complexity findings. A green gate is not a claim that those findings are fixed.

Publication is held. The correction replaces wildcard imports with explicit names and extracts existing validation/frame/upload blocks into private helpers. It retains the same comparisons, identity/resource/geometry/persistence guards, error ordering, draw order, tests and limits. No exclusions, suppressions, threshold changes or new-code baseline changes are introduced. Changed-source review, all owning gates and corrected committed-main Sonar remain required. The earlier bounded native journey stays bound to `bd506f9`; independent combined source review supports scoped behavior-equivalence reuse without relabelling that old execution.

The first hosted correction head `b184e47` failed compilation on all three hosted platforms: `traffic/combat.rs` still uses `MAX_TRAFFIC_ACTORS`, which was missing from its new explicit import list. Coverage compilation failed for the same reason; documentation passed. The follow-up adds only that existing constant to the import list, without changing its value, loop bound or any guard. The failed logs remain retained. No owning qualification ran on the failed source. Corrected `b06cb87` passed independent combined source review, all five required hosted checks, and Mac/Linux/native Windows owning qualification: each passed 288 core, 169 desktop and 3 explicit observer tests (460 top-level Rust cases), 88 Python tests, 40 Markdown files, formatting, all-target checks, strict Clippy and a fresh locked release build. Nested subprocess summaries are not extra cases. Native Windows used its actual win32 Python interpreter; Root read-only WSL auditing is separate. The current signed Mac binary rendered the title and closed normally with exit zero in a fresh empty isolated slot, without creating a commander. Root source/process verification after short jobs was delayed; no visibility rerun or retrospective live-unit claim is made. Corrected committed-main Sonar and newly bound release archives remain pending.

Signed Mac and unsigned Windows v0.6 candidate archives under `8b81a77` were prepared and independently extracted, but were not published or relabelled as this correction. Their exact old identities and the public v0.5 release are preserved. Apple notarization remains a separate required-agreement blocker.

## Current NPC qualification

Exact source `bd506f9f9a8390bceecc4fe76dce5f60ffc6e410`, tree `452c9c4e461c15e8b94f47f3e13f01913bcafb74`, passed whole-source review. Mac, Dell Linux and native Windows each passed 288 core, 169 desktop and three explicit observer tests: **460 top-level Rust cases**, plus 88 Python tests, 40 Markdown files, formatting, all-target compilation, strict Clippy and fresh locked release builds. Nested subprocess summaries are included, not extra cases. All five hosted PR jobs passed at this exact head. Main integration, exact-main Sonar and the next public release are pending.

The signed Developer ID app ran on Apple M5 Pro Metal from a genuinely new isolated commander. Ordinary purchases charged 22.6 CR for one Food tonne and 180 CR each for two missiles, leaving 337.4 CR and five genuine rounds. Actual travel reached Renas. Its admitted SH025 trader retained seven Textiles and its paid pilot bank; the pirate pursued and fired real NPC Pulse hits. Two purchased player-owned missiles hit native pirate surfaces at ticks 8830 and 8879, debiting NPC shields/energy while incoming fire damaged the player. Three born rounds remained; no bounty, loot or cash award appeared. Four actual view selections and F4 safe/unlock were observed. This is bounded gameplay evidence, not all seven populations or full 1337 parity.

The same player escaped through ordinary controls and crossed the real station aperture, docking at tick 11647, position `[-11.192342, 0, 134.98325]`. Normal station reception restored resources. Normal Save/Quit exited zero; a fresh process with the same isolated save directory continued with all 18 public observer lines byte-identical, then also exited zero. G2 independently audited the complete source/binary/checkpoint/call/image custody and cleared this bounded journey with explicit limits. Original PNGs and raw calls remain retained externally; no image or save was manufactured.

Successful player Pulse contact, an NPC kill, more than three actual projectiles and native failed-write injection were not observed on this head. The passing automated suites cover their own declared cases; those are not native observations. Five other NPC roles, NPC-owned missiles, additional hulls, full equipment, memory/FPS/window-focus and commercial/notarization acceptance remain open. Older menu/store/practice native evidence stays bound to its original head and is not presented as a repeated run.

Evidence limitations are preserved: earlier immediate F5 copies captured prior phases, and paused view requests did not prove camera selection. Later settled copies and actual view images supply the bounded evidence. A post-exit accessibility observation accidentally reopened a no-argument title process, creating only an empty default session lock, with no Continue/New Commander or commander save. G1 revalidated and terminated that exact unintended process; it is excluded from normal-exit acceptance. The correctly isolated cold process was the sole remaining app before Continue. No byte-unchanged default-directory claim is made.

The released v0.5 Mac archive already passes strict deep Developer ID signature verification. Actual Gatekeeper assessment rejects it as `Unnotarized Developer ID`; stapler reports no ticket. Re-signing alone cannot resolve that result. Apple notarization remains blocked by the required-agreement HTTP403, with no unchanged retry, legal acceptance or security bypass.

## Retained NPC failures and correction scope

Earlier results remain historical failures: `2b7b350` had 282 core PASS / 4 FAIL, `4e83640` had 284 PASS / 2 FAIL, and Dell `3a53949` had 285 PASS / 1 FAIL at the seven-round cold checked-save call. Its shared error did not retain the exact rejected guard or values, which remain unknown. Mac `3a53949` and `75a88c0` passed 455 workspace tests but failed their respective strict Clippy stages. They were not complete qualified previews.

The final source retains changed public pursuit/obstacle-aware return fixtures, all original assertions and limits, equivalent Clippy corrections, and the independently demonstrated canonical native-ray endpoint correction. Both new endpoint regressions passed on all three platforms. The source counterexample proves an arithmetic consistency defect; the later passing runs do not recover the earlier Dell failure state or establish its exact cause. See [NPC missiles](NPC-MISSILES.md) for the retained geometry and replay boundaries.

Reviewed against actual delivery evidence on 17 November 2026. This document distinguishes installed gameplay from source awaiting execution. Update it with every delivery or material acceptance change; test counts belong to their exact source.

## Cockpit Services Preview v0.5 delivered

Compiled source `beab907` passed independent correction review. Mac, Dell Linux and native Windows each passed 372 top-level Rust tests (229 core plus 143 desktop), 88 Python tests, 37 Markdown files, formatting, all-target check, strict workspace Clippy and fresh locked release builds. All five required hosted checks passed on that source. Nested subprocess summaries are not additional cases. The correction adds eleven App callback tests and three equipment-review tests, retaining every original assertion and the unchanged core, Profile, Session, renderer, assets, dependencies and save format.

The new Developer ID signed Mac qualification app completed the bounded check on that actual executable: all five docked pages with keyboard/mouse, presented trade and same-item modular store/refit reviews, insufficient-credit refusal, nine missile indicators, actual launch and four flight views, paused-input refusal, failed-save preservation and normal Save/Quit/cold Continue. Both gameplay processes exited normally, and the read-only public decoder reported byte-identical pre/post-cold projections. The run used a copy of the owner's earlier genuinely earned checkpoint in a new isolated slot; it did not repeat the funding journey or touch a player profile. A separately recorded extra title-only instance was closed without Continue or New Commander and supplies no cold-acceptance evidence. Final receipt custody is recorded separately from execution; short completed processes are not relabelled as Root live observation.

The original failed main `10d94d6` remains recorded: coverage imported correctly and all 15 source findings cleared, but its unchanged quality gate failed at 77.1 percent (236 of 306 changed lines, 70 uncovered), with 88.0 percent overall line coverage. The Previous version baseline was `8230456`, with no ignored condition. The correction's actual hosted LCOV/XML reports cover 256 of those same 306 original lines, or 83.66 percent. This conservative comparison gives zero credit to 28 unmapped original App lines and to manual source correspondence; it does not replace the denominator with a later baseline. The comparison reproduces the original 236/306 from the failed reports and returns 0/306 when measured hits are removed.

The App seam returns simulation errors and physical-key dispatch decisions to the event-loop edge, retaining actual fail/exit behavior and shared focus/occlusion reset. Tests exercise real World held controls, braking, inactive frames, pause and catch-up contact, presented search text, repeat filtering and input resets without a GPU or fabricated event loop. Typed error-result fixtures cover classification separately from real World execution. Equipment tests retain actual item identity, resources and cash through store/refit and disk/cold custody; a presented 180 CR missile offer charges once; failed fitting writes preserve the complete game and previous save; invalid options, stale slots, unknown nodes, counterfeit instances, unsupported configuration and unaffordable Mining purchases create no confirmation authority.

Protected main `07f16783e383f9979e9e4668762d91f1ed470182` passed all six hosted jobs and exact-version/revision Sonar with zero issues, no ignored condition, and 92.3 percent project new-code coverage (227/246). That project total includes 189 embedded docked-test lines; App itself has 38/57 changed lines covered. The original 306-line comparison above independently remains 256/306. [v0.5.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.5.0-preview.1) is now published with a verified immutable annotated tag, all four anonymous downloads, complete 882-file Mac and 358-file Windows payloads and extracted Developer ID signature. The actual release receipt was durably saved before v0.2 and its matching tag were removed; v0.5/v0.4/v0.3 remain. Installed title/render/normal-close smoke passed without creating a commander. Tagged main and compiled `beab907` differ only in two Markdown files; their other 194 tracked files match. No main rebuild is claimed. The five Session fallback/error gaps remain reported; no impossible World or menu state was added solely for coverage. Actual event-loop/GPU fatal-path injection, compact resize, sustained minimize and held-key focus-loss remain unobserved natively. Original XPC memory findings, FPS/race evidence, full-game/fleet and notarization acceptance remain open. No exclusion, threshold, baseline, dependency, asset or gameplay rule was weakened.

## Prior coverage-path correction

Main `8230456` passed all six hosted jobs and returned a Sonar gate OK with the small-change condition ignored, invalid Python source directories, missing module-relative Rust reports and 15 open source findings. PR 36 corrected report attribution and those findings; its exact-main changed-coverage failure is recorded above. The normalized Python report retains every original line/branch measurement and raw input, and refuses ambiguous, missing, outside-project or traversal paths. The six report-path tests and all existing Python tests passed, 88 total. No old native binary was rebound to changed Rust source.

## Historical first coverage correction

Protected main `0515e63` passed platform tests, documentation and the coverage-report job, then failed Sonar's unchanged 80 percent new-code coverage gate: all 70 new executable Python lines in the two docked reference tools were unmeasured/uncovered. The original Python coverage configuration included only top-level `tools`, while the new helpers live under `crates/meridian-desktop/src/docked_screens/tools`. Publication is held; the qualified signed local Mac package is separate from a public release.

The following correction expands measurement to those nested helpers and adds eight synthetic-schema import/integrity tests. It exercises complete ordered world/object extraction, fixed immutable Git-read arguments, scalar/list/boolean TSV handling, content hashes, wrong revision, same-size tampering, malformed world ordering/nonfinite coordinates, unknown object/specification identities, authored-test inventory, document links and required CLI arguments. The CLI adapters expose `main(argv)` for direct testing; their existing build/verify assertions are unchanged. All 82 Python tests pass locally with coverage 43/43 lines for the importer and 36/36 for the verifier (79/79 combined, 100 percent), including actual command-line refusal when the required reference argument is absent. These fixtures are not original content, asset provenance or gameplay acceptance.

The first correction passed Linux and macOS but its native Windows Python job reported 80 passing tests and one failure: the importer hashed LF output while Windows text writes generated CRLF. The changed correction writes canonical UTF-8 bytes for generated TSVs and SOURCE.json, and adds an eighth test checking raw Unicode/LF bytes against every manifest size/hash. Existing integrity assertions remained unchanged. The corrected final Windows job and all five required PR checks passed at `e045c54`; PR 35 merged as main `8230456`.

That Python-only correction changed no Rust, game assets, dependencies, save format, native controls or compiled payload. Its review and final-head checks passed. The later `8230456` Sonar result still had invalid attribution and open findings; PR 36 corrected those, and its distinct changed-coverage failure is recorded above. Prior failures and Previous version baselines remain retained without waivers. Native evidence applies only to its actual qualified source and explicitly verified unaffected bytes.

## HUD, docked screens and initial modular equipment candidate

Candidate `e470017` passed whole-source review and corrections, then macOS, Linux and native Windows each passed 358 top-level Rust tests (229 core plus 129 desktop), 74 Python tests, 37 Markdown files, formatting, workspace checks, strict Clippy and a locked release build. The five required hosted PR checks passed. These results qualify the composed candidate, superseding the earlier unrun standalone modular-tool and paid-missile packets; they do not qualify subsequent equipment or mining branches.

Bounded actual signed Metal qualification passed all five pages, keyboard/mouse actions, four flight views, ordinary trade/refusals, seven genuine funding legs, failed-save rollback, paid Mining Laser purchase, same-item store/refit, six additional missiles and a fresh cold Continue retaining nine missiles and 410.6 CR. All three native processes exited zero. Root verified receipt/checkpoint/observer and raw CUA custody. See [docked preview qualification](DOCKED-PREVIEW.md) for exact limits. Minimum compact native size, exact Roll label and native forced-skip/stale-review injection remain unobserved; memory/FPS remain unresolved. No new public release or full-equipment/mining/fleet acceptance is claimed.

The HUD implementation integrated through PR 34, followed by corrections in PRs 35 and 36. The callback correction still needs final protected integration, exact-main CI/Sonar and new canonical package/download verification. The existing public v0.4 preview and all previous installed previews/profiles remain separate. Following development includes quantity trading, physical mining, energy/laser equipment, explicit XYZZY/Commander Clarke, further authored hulls and all seven requested NPC populations. Changed source tests remain unrun until their own owning execution. New missions follow core gameplay.

## Published Flight Lesson Preview 3

[Flight Lesson Preview v0.3.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.3.0-preview.1) is published for macOS arm64 and Windows x64. Its immutable annotated tag resolves to main `a583b61e4e4536003414ee9f5448131744f62eb2`, tree `ab0530464560eccb23bba6adee62189a1b2148f0`. The compiled source is `152ac26ba848e2ac0c8cb63efec016a10b383155`, tree `a0bb78afde77f3e0298c1e99224fdf90621b229d`: 136 of 139 tracked blobs match, and only README, this status document and the flight guide differ. The trees are distinct; this does not claim a main rebuild. Mac, Linux and native Windows each passed 175 core plus 56 desktop tests (231 top-level Rust cases), 74 Python tests (54 importers plus 20 publisher), formatting, strict Clippy and release builds on that compiled source. Nested subprocess summaries are excluded. [Exact-main CI 43897133293](https://github.com/stephenlclarke/meridian/actions/runs/43897133293) passed all six jobs, including exact-SHA Sonar with Previous version policy and zero open findings.

The signed local `Meridian Flight Lesson Preview.app`, adjacent launcher and Read Me are installed. Use `Launch Meridian Flight Lesson Preview.command` for its separate Application Support saves-v10 directory. Root checked 867 archive payload files and 1,133 local artifact/reference files, with retained before/after evidence for 27 prior installed artifacts, six profile metadata entries and four archives. Those prior artifacts and profile metadata remained unchanged. Installed Metal title/render/normal close exited zero; the new profile has only a normal zero-byte session.lock and no commander save. The retained qualified unsigned executable was signed; its executable text and UUID match the qualified native binary.

Researcher published in its existing separate session using the authenticated MBP fallback. Anonymous public downloads of both ZIPs, checksums and metadata matched recorded hashes and sizes. The downloaded Mac archive passed all 867 payload hash/mode checks and strict deep Developer ID/hardened-runtime verification. The Windows archive has 341 payload files plus its manifest and passed ordinary native extraction. Both portable saves-v10 directories are empty. Windows remains unsigned, requires the VC++ x64 runtime and has no native interactive gameplay acceptance. macOS is not notarized. Exactly three previews are retained: v0.3, v0.2 and v0.1; no pruning was needed. Publication does not gate subsequent gameplay work. Scoped flight/reception native results and their limits are recorded below.

## Earlier installed and published gunnery preview

[Gunnery Attempts Preview v0.2.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.2.0-preview.1) is published for macOS arm64 and Windows x64. Its annotated tag resolves to qualified main `16d6ddbc8779ee827d5b0d055dc5c5d874bd9eb8`, tree `d5cf84d867b719c9c97d9d3114f2ffba73da27a9`. The compiled runtime is `8d035a8ab7a56f59e909ee7b520b83a4ff538529`; all 131 tracked blobs match that main tree. Mac, Linux and native Windows each passed 159 core plus 49 desktop tests (208 top-level Rust cases), 74 Python tests (54 importer plus 20 publisher), formatting, strict Clippy and release builds. Nested subprocess summaries are excluded. [Exact-main CI 43875793280](https://github.com/stephenlclarke/meridian/actions/runs/43875793280) passed all six jobs, including exact-SHA Sonar with Previous version policy and zero open findings.

The signed local `Meridian Gunnery Attempts Preview.app`, adjacent launcher and Read Me are installed. Use `Launch Meridian Gunnery Attempts Preview.command` for its separate Application Support saves-v9 directory. Root checked 867 portable payload files and 685 local evidence/artifact files, including the new installation and unchanged prior installed artifacts/archives. Installed Metal title/render/normal close exited zero; the new profile contains only a normal zero-byte session.lock and no commander save. The original packaging helper incorrectly rejected that lock and exited one after successful installation/smoke. Its failure was retained; a changed archive-only finisher passed without another game/build/sign/install run. The in-memory pre-install player-profile stat baseline was not retained, so no before/after profile-stat claim is made.

Researcher published in its existing separate session using the authenticated MBP fallback after MBA's existing login failed. Public anonymous downloads of both ZIPs, checksums and metadata were verified. The actual public Mac archive was extracted and passed strict deep Developer ID signature and hardened-runtime checks. Windows uses the qualified release-profile executable; its package root was shortened after a retained native MAX_PATH extraction failure, and ordinary native extraction then passed. Windows remains unsigned, requires the VC++ x64 runtime and has no interactive gameplay acceptance. Both portable saves-v9 directories are empty. macOS is not notarized. At that publication two managed previews were retained; none required pruning. Publication does not gate subsequent gameplay work.

## Earlier installed durable missile preview

Gameplay main `ab238c3fd7e9cea51843c2fcf17d5ecf87bca60b`, tree `f9e91748dd2b16e21042252f5025b39a083c284a`, is the protected merge of [PR 19](https://github.com/stephenlclarke/meridian/pull/19). The signed local `Meridian Durable Missiles Preview.app`, adjacent launcher and Read Me are installed. Use `Launch Meridian Durable Missiles Preview.command` for its separate saves-v8 directory. The installed signed executable SHA-256 is `8dd29e10ee516aafd7eeebea47b3c2a74e2ff265318d8ed405414ec3eca294d6`. Root verified all 24 staged/installed files and modes, strict signature validity and 197 unchanged prior artifact files/modes across eight earlier bundles and adjacent files. Normal installed Metal title/render/close exited zero without creating a commander save. No player profile was accessed by the installer.

Mac, Linux and native Windows qualification passed 148 core plus 45 desktop tests: 193 top-level Rust cases. Each importer suite passed 48 tests. Nested subprocess summaries are not additional cases. Genuine native Windows Python and WSL Python are recorded separately. [Main CI 43848254042](https://github.com/stephenlclarke/meridian/actions/runs/43848254042) passed all six jobs, including exact-main SonarQube with Previous version policy and quality gate PASS. Headless Windows qualification does not establish Windows GPU/input acceptance.

The six Markdown files changed between qualified runtime `58f45c8` and the delivered main tree were independently reviewed; every other tracked blob was identical. G1 rebuilt and signed exact committed main. Its unsigned release executable was byte-identical to the gameplay-qualified candidate, and signed/unsigned text sections matched. Earlier failed sources and their corrections remain separate evidence.

## Actual gameplay evidence

The delivered sequence has qualified actual Metal flight, physical docking, market transactions/native kg/g goods, funded capacity refusals, eight identified original G02 freight deliveries, once-only 730 CR/trusted clue, seven-delivery and completed cold Save/Quit/Continue, unsupported-format refusal and explicit new-game safeguards. Later scoped previews added paid equipment, fitted Pulse fire, harmless practice beacons/reception and ordinary station impacts with permanent attempt failure.

Finite missile qualification observed F1-F4 controls, actual three-to-zero owned-round consumption, original missile mesh rendering, pending-projectile pause/quiet behavior, a first missile practice hit, real station obstruction with legal 64 and permanent failure, and dock/relaunch without ammunition replenishment. At 640 by 360, critical missile HUD rows were visibly checked. Opaque item/projectile IDs are tested in core/desktop, not exposed as native UI evidence. Live player-hit and full T02 acceptance remain open.

## Qualified durable missile source

Reviewed candidate `58f45c84f224bc42616073d73294d055ca1afc89` retains complete missile sessions in version 8. Mac, Linux and genuine native Windows each passed 148 core plus 45 desktop tests (193 top-level Rust cases), 48 importer tests, documentation/format/compiler/strict Clippy and desktop builds. Root verified source, execution records, raw logs and signed/retained artifacts. Spawned child summaries are excluded from top-level counts.

The signed staged arm64 app ran on Metal/Apple M5 Pro. Actual process quit/cold Continue passed with lock/arm retained at tick 918, paused live missile at tick 929 with age 6/cooldown 54, first impact, all three consumed/ended rounds, physical docking and relaunch without refill. Pending projectiles kept quiet time at zero; true ends reached and retained 180 quiet ticks. Original item/projectile/emission origins, remaining ownership and cash were compared across retained checkpoints. Native invalid-checksum F9 refusal preserved the live session and rejected file; public F5 then republished the same live gameplay fields. Thirteen recorded build/app processes ended normally.

Isolated copied version 4-7 saves loaded and saved through version 8 while the original files stayed unchanged. Paid gear, inventory IDs, money, markets, navigation and weapon resources were retained. Paused v4/v5 checkpoints kept their exact ticks. Unpaused v6/v7 compatibility sessions advanced a few UI ticks; v7 then received an explicit pause command. These are genuine observed transitions, not identical raw-file claims.

Root audited the sealed native packet and its 19 retained v8 checkpoint files plus eight original/continued compatibility files. Some intermediate UI metadata records earlier contents of an overwritten slot without a retained exact copy; those records are not independent immutable byte evidence. Named retained checkpoint copies and their source bindings/checksums underpin the state comparisons. The read-only observer inspects bounded fixtures, not the full semantic graph; core/host tests provide separate validation.

Native v8 station-hit/interception cold journeys were not repeated; their exact core regressions passed. A genuine live player hit and full T02 acceptance remain open. Protected integration, exact-main CI/Sonar, exact-main rebuild/signing and the separate installed v8 delivery have passed. The scoped native candidate evidence retains its original source identity; installation does not broaden those acceptance limits.

## Qualified attempt closure and retry

Current source adds [reviewed closure and retry](SAFE-GUNNERY-ATTEMPTS.md): Shift+5 reviews failed or incomplete closure at the actual Avenor berth; Enter publishes the save before committing live state, while B cancels. Shift+3 reviews a new attempt after terminal settlement. The HUD uses the current attempt outcome, independently of a previous first trace; I shows retained outcome counts and first-clue status. No refund, reward or ammunition reset occurs.

Candidate `3b5a18b` passed 159 core plus 49 desktop tests (208 top-level Rust cases), 48 importer tests, strict Clippy and release builds on Mac, Linux and native Windows. Nested child-process summaries are excluded. Signed Metal qualification and Root audit covered failed/abandoned closures, explicit retries, paused live retry continuation and two receptions with one retained first trace. Twenty-three named v9 files, seven cold comparisons and ten normal process exits were checked. Six unpaused docked cold sessions advanced ordinary UI ticks; the paused live retry preserved every observed state field. A misaligned approach was recovered with public F9 from the owner's retained valid checkpoint, then a corrected physical approach; both paths remain in evidence. The read-only observer is not a full semantic validator.

Joined candidate `3b57229ac15e1d6c37d2579c1ce667136571db3d`, tree `18d261938d883e89c9d5943131d63ca6b3cda61c`, passed independent whole-source review and current Mac, Linux and genuine native Windows checks: 159 core plus 49 desktop tests (208 top-level Rust cases), 68 Python tests (48 importers plus 20 release tooling), 28 Markdown files, formatting, workspace check, strict Clippy and release builds. Root verified all 131 source pins per platform and Dell's 60 retained artifact files. Short compiler jobs finished before Root process observation; their raw START/terminal/log records were verified later without visibility reruns.

Four current-source Metal/M5 Pro processes exited normally after affected closure cancellation/confirmation, explicit retry and cold Continue, incomplete abandonment, completed history/new-attempt handling and paused live missile HUD/F5/F9 checks. Root checked 206 immutable references and nine valid save snapshots, and visually reviewed history and missile rows. Four misbound intermediate captures were preserved and excluded; correctly bound terminal saves supplied final history/missile evidence. The first run's final mutable slot is bound by its hash to the next cold START, rather than presented as a separately retained final snapshot. Seven mutable slot references are excluded from immutable proof. Paused missile gameplay bytes match the copied parent outside the documented UI publication counters and checksum. A title-only CUA auto-relaunch was closed before Continue/New and supplies no acceptance. Parent flight/reception journeys remain parent-only evidence.

Commit `705c096` only updated documentation and retained the qualified code/assets. The protected merge is main `9f08211`. Its actual Sonar analysis failed: new-code coverage 66.7% against 80%, HUD complexity 31 against 30 and a new lifecycle wildcard import. Eighteen of the previous 19 findings closed; the remaining old finding is HUD complexity. The coverage report identifies nine uncovered station-service importer lines. A changed correction extracts the unchanged HUD panel-control text, names lifecycle imports and adds six importer conversion/refusal tests. The full Root Python suite now passes 74 tests; the Food validation helper has 100% local statement coverage. Whole-module coverage is 80.6% because legacy CLI lines remain unexercised; no module-wide 90% claim is made. Corrected source `8d035a8` subsequently passed all three platform lanes as recorded above. Protected main `16d6ddb` passed exact-main Sonar with zero open findings. The nine prior uncovered lines have actual hits in both the hosted Python coverage XML and explicit main-branch Sonar source data; whole-module coverage remains 80.6%, with 13 legacy CLI lines uncovered. This analysis had no new-coverage gate condition, so it establishes no new-code coverage percentage. No gate, threshold, exclusion or assertion was changed. V9 packaging and publication are complete as recorded above. The installed and published v8 previews are unchanged. Full T02, live player-hit and broader acceptance remain open.

## Earlier GitHub preview distribution

[Durable Missiles Preview v0.1.0-preview.1](https://github.com/stephenlclarke/meridian/releases/tag/v0.1.0-preview.1) is published for macOS arm64 and Windows x64, with an immutable annotated tag at gameplay main ab238c3fd7e9cea51843c2fcf17d5ecf87bca60b. All four downloadable assets matched their recorded checksums; the downloaded Mac app passed strict extracted Developer ID signature verification. Windows retains the qualified unsigned development-profile executable from 58f45c8, with byte-identical non-Markdown source through ab238c3; native Windows gameplay remains unobserved and the Visual C++ x64 runtime is required. No prior release needed deletion. Future publications retain only the newest three managed previews.

The publisher correction merged through PR 22 after the retained a704771 Sonar failure. Its 20 offline regressions passed, and corrected main analysis reported 100% new-code coverage and a passing gate. Earlier badge main 992ef7a passed all six CI jobs and exact-SHA Sonar. Main 9f08211 subsequently closed 18 of those 19 findings, retained the HUD complexity finding and introduced a lifecycle wildcard finding; its coverage gate failure and completed bounded correction are recorded above. No gate, threshold or assertion was weakened.

Dependency notice coverage was independently reviewed for the actual Mac 80-package target graph; Windows retains its separate 99-package notices. The hexf missing canonical-text documentation gap and nine Mac canonical bindings have factual source/text review receipts. Original author-file absence, published attribution, canonical provenance and the upstream Apple SDK policy remain explicit. This is no blanket legal/commercial clearance. At that earlier checkpoint Apple agreement HTTP403/notarization remained unresolved; the current app-specific Preview 8 acceptance is recorded above. Memory qualification and full gameplay acceptance remain open; Windows signing requires a suitable trusted identity and no certificate purchase or service enrollment has been made.

## Save compatibility

Preview 8 writes V17 with its EMP content fingerprint and refuses unsupported older formats/content without repair or migration. Keep its Mac `Meridian EMP Sonar Preview/saves-current-emp-2d5f4a5` and Windows `saves-emp-2d5f4a5` profiles separate from all previous previews. A shared version number does not make earlier V17 content compatible. The download contains no actual player or test save.

The historical Flight Lesson Preview wrote v10, retaining T01 permission, measured endpoints, view, terminal history and first trace. Explicit v4-v9 readers preserve their supported gameplay boundaries. Use its dedicated saves-v10 profile.

The earlier Durable Missiles Preview writes version 8, including arm/lock/cooldown, actual consumed pylon items, live/ended projectiles, motion/contact history and practice receipts/quiet state. Exact supported v4-v7 readers retain genuine prior unused missile stock; a used-v7 migration is never invented. Versions 1-3 remain unsupported. Invalid candidates refuse without repair, fallback, re-emission or stock grants.

The earlier Gunnery Attempts Preview writes v9 with bounded attempt history, terminal receipts and the first-trace pointer, and explicit v4-v8 readers. Use its dedicated saves-v9 launcher/profile; retain earlier preview profiles separately. No used-v7 migration is invented.

The earlier installed Finite Missiles Preview still writes v7 and refuses saving/restoring after any missile use. Keep its dedicated profiles and all earlier previews unchanged. Use the delivered v8 launcher for its separate saves-v8 directory; opening the bundle directly uses the default save location.

## Open acceptance and distribution limits

- Memory qualification is unresolved. The original in-flight scan reported 416 objects/19,936 bytes in three XPC root cycles. Later cold and instrumented zero scans did not reproduce the original fresh setup/age trigger. They establish neither a cure nor OS-only responsibility; no evidenced source fix exists.
- Windows game/GUI execution, moving EMP-disabled coast, Help interruption during held U and the exact native 1,800/1,801-tick recovery boundary remain unobserved. Sustained minimize, held-key focus-loss, measured FPS/p95 and race evidence remain open. The minimum-size missile HUD check does not qualify all window behavior.
- The current Preview 8 Mac artifact is Accepted, stapled and independently validated as recorded above; older HTTP403/HTTP401 observations are historical and no older ticket was inherited. Retained original-input obligations and the upstream Apple SDK policy remain commercial-distribution limits. No blanket legal/commercial acceptance or unchanged notarization retry follows.
- Full first-playable/release acceptance, all 171 expanded fleet and all 64 expanded mission acceptances remain separate and open. Legacy baseline is 23 of 162 ships plus four of six stations. Source catalogue entries are not accepted playable hulls.

Earlier exact-source tests and failures remain in Git history, merged PRs and retained delivery evidence. They must not be transferred to a newer source or counted as new acceptance. Historical feature contracts describe their original boundaries; this page records the current delivered checkpoint.

## Delivered original flight and reception

The [T01 flight lesson](FLIGHT-RECEPTION.md) candidate `152ac26ba848e2ac0c8cb63efec016a10b383155`, tree `a0bb78afde77f3e0298c1e99224fdf90621b229d`, passed independent whole-source review. Mac, Linux and genuine native Windows each passed 175 core plus 56 desktop tests: 231 top-level Rust cases, including all 23 new T01 entries. Six filtered child summaries per lane are excluded. Each lane also passed 74 Python tests (54 importer plus 20 publisher), 29 Markdown files, formatting, workspace checks, strict Clippy and release builds. Root checked all 139 source pins per lane, both Dell built/retained binaries and all 236 copied Dell artifacts. Short Dell jobs and the 11-second Mac release ended before Root process inspection; delayed immutable verification supplies their evidence, with no live-observation or visibility-rerun claim. Root observed the Mac make job and staged app live after actual START.

Shift+1 reviews consent or reception; Shift+2 reviews cancellation; C opens lesson details; 0/1/2/3 request World-owned front/rear/left/right views. The host publishes checked proposed saves before committing live state. Actual store-failure, dropped preparation, stale authority, shared occupancy, fit, compatibility and corruption regressions passed. The original docked review-lifetime defect and default HUD row overflow were corrected before qualification, with new regressions and unchanged assertions/row budget. The internal fatal-reducer fixture remains separate from native player-hit or damage-save acceptance.

The signed staged Metal/M5 Pro app used a new commander created through N in an empty isolated saves-v10 directory. Actual Back preserved an empty lesson ledger, delayed consent succeeded after ordinary docked ticks, early reception and in-flight cancellation refused, and normal launch/brake/yaw/thrust created a measured closing pair at ticks 9738-9739, ranges 1273.3225 to 1273.2316 and alignment about 0.004 degrees. Genuine Avenor PhysicalEntry followed at tick 15328; separately reviewed reception committed at tick 20083. The account remained 7200 tenths, and equipment, missile ownership, pulse state and markets were unchanged through the lesson. One native completion recorded its first trace. Two completions are current core-test evidence, not two native journey claims.

Actual quit/cold Continue retained completion, reading and trace. A second consent, Back from cancellation, delayed confirmed cancellation and fresh consent retained history and the first trace without a payment or refill. A camera-only second launch used actual existing T02 consent/beacons and spent one real missile after the lesson resource-conservation proof. Front, active Rear, Left and Right directions were observed; paused Right view survived a second actual cold Continue. All gameplay fields in the two retained cold pairs matched except the expected UI publication counters. Three native processes exited normally. Root checked 117 immutable references, 27 retained v10 checksums, 33 capture save-path bindings and six actual screenshots. Two pulse-only capture metadata files lack a save-path field and supply no save binding.

The first requested Rear frame remained Front because the World was paused; it is excluded from Rear proof and a later active Rear frame supplies that observation. Transient pulse flashes were not clearly captured, including later live attempts. No native all-view pulse-render pass is claimed or inherited from the camera unit test. The source-pinned wire observer covers bounded empty-freight fixtures, not the full semantic graph; actual cold Continue exercised the real loader. Original installed apps, profiles and the prior public v9 archive remain separate and unchanged.

Version 10 retains measured endpoint, permission, fit, terminal and first-trace chronology with explicit v4-v9 readers. These results remain bound to compiled source `152ac26`; subsequent documentation-only changes do not become new native runs. Protected integration at `a583b61`, authoritative exact-main CI/Sonar, separate v10 installation and GitHub publication have passed as recorded above. Full missions, fleet, genuine live player hit, memory, performance, commercial and notarization acceptance remain open.

## Qualified source: original navigation and trade

The station [Navigation and Trade lesson](NAVIGATION-TRADE.md) connects the selected goods to T04 consent, purchase, sale and the return to the issuer. The chart destination candidate adds selection among the three live markets, checks current fuel and fitted reach before confirming, and verifies historical reach when loading a saved plan or journey.

On native Windows, `90ba23e8` passed both new chart scenarios, all 22 core navigation trade tests, all six desktop trade lesson tests, the 11 desktop `help_tests` cases and strict workspace Clippy. The core case bought the 14 LY navigation upgrade, flew Avenor–Lareria both ways, paid 19.8 CR for fuel and loaded the completed record after storing the upgrade. The desktop case selected Lareria from the Renas chart, continued with the original tonne, paid 21.4 CR to refill and returned to Renas for the zero-cash debrief. The focused cases are included in the suite counts.

On native Windows, `991b7ebf` passed all six trade lesson tests and strict workspace Clippy. The Food round trip kept the original tonne, charged a net loss of 9.8 CR and awarded one clue after the debrief. The new market callback initially failed because it tried to cancel an unpainted review. At `458c0b7c`, the corrected test checked the refusal, presented the review, cancelled it and continued the selected Furs plan from disk. All 24 Help tests passed on that revision, including the market callback.

The [T04 slice](NAVIGATION-TRADE.md) on compiled source `bb5862ba071959aa2e86d71d92f02e22320ea195`, tree `1e3863468da1ebb00fe8369cb44f94df3772001a`, adds separate consent and selected route/stock/current-fit confirmation at the existing Avenor/Renas main berths. It reserves capacity without buying, binds an identified ordinary tonne to its actual purchase, fuel-debited journeys, same-tonne destination sale and physical return, then prepares separate zero-cash reception and a once-only family trace. Profile publishes ordinary purchase/sale/refill and lesson candidates before committing live state. Actual G02/T02/T01/T04 owners share the original three-active/128-record bounds.

Whole-source review and bounded corrections passed. Mac, Linux and genuine native Windows each passed 192 core plus 62 desktop tests: 254 top-level Rust cases, including the seventeen new core and six desktop entries. Each lane passed 74 Python tests, 30 Markdown files, formatting, locked all-target checks, strict Clippy and locked release builds. Nested cold-child summaries are not extra cases. Root verified all 148 source pins per lane, actual START/terminal/tool/log identities and built/retained release artifacts. Short jobs finished before Root process observation; verification was delayed after START, with no visibility reruns or retrospective LIVE claim. Native Windows MSVC/Python win32 remains distinct from WSL/Linux Python.

The fuel-history correction binds actual plan/end refill counters and a continuous tank chain, rejecting checksummed receipt deletion while retaining Food loss of 98 tenths and Minerals profit of 78 tenths. Test-setup corrections use the immutable original Food-to-Furs display order and release the parent save lease before genuine cold-child continuation. All transaction, marker, cash, trace, stale-review and writer-failure assertions remain. The iterator-only Clippy correction preserves the last matching real journey. Earlier failed sources/results remain separate; no assertion, gate, threshold or lint suppression was weakened.

The compiler release artifact is arm64, 7,592,656 bytes, SHA-256 `798e272f177dc3b6485d2d8c36ed768d5cde885645292d805fb2b6166d325bac`, UUID `F0D8FC32-A9E3-358A-B2AF-CA54D39FCAAD`. The separately verified Developer ID Application executable is 7,566,800 bytes, SHA-256 `7459a8c95ef34b93d77fbb0e15c90c87e669509a6ceb59dac9812683c938ebe9`, with the same UUID and executable text. Its actual Metal T04 journey passed on the MBP: fresh consent/plan, ordinary Food purchase, physical Renas entry, same-tonne sale, paid fuel, physical Avenor return and separate reception. Buy 226, sale 196 and fuel 68 tenths produce a real loss of 98 tenths and final primary-trip cash 7102, zero lesson payment and one trace.

Three actual Quit/cold Continue pairs preserved the held, sold and completed states at paused ticks 14738, 27074 and 43027. Four actual purchase/sale/refill/reception writer failures preserved the old file and relevant live state. Back, early/wrong-site NotReady, fresh consent, cancellation without refund/restock and CargoPresent refusals were observed. Root independently verified 649 sealed payloads, 27 checkpoints and their three ten-domain cold comparisons, 148 source files, 440 app resources, the signature and preservation of 32 prior installed artifacts and six prior profile metadata entries. The extra title reactivation after one quit is excluded from cold qualification; its preservation evidence is retained. Supported app selection succeeded after an explicitly longer supported outer request; this does not establish a permanent adapter repair or the old timeout's inner cause.

Current correction `c3a71e91c5e7fd0be30c3a047355e085dee5f508`, tree `6ecda1d9e0a7b8c722537be2eb1029e7ce58a07d`, names trade controls 4/5/6 in the invalidated-review hint. Mac and native Windows each passed 254 top-level Rust tests, 74 Python tests, 30 Markdown files, formatting, workspace checks, strict Clippy and locked release builds. All five required hosted checks passed on that exact head, including Linux. The existing stale/Continue case checks the new guidance and unchanged live/disk state. A fixture-name correction adds an atomic per-process sequence without changing any testcase or gameplay assertion; the earlier `AlreadyExists` failure remains separate evidence, with no invented clock/concurrency diagnosis.

The current arm64 compiler artifact is 7,592,656 bytes, SHA-256 `fc4b4200529570a7d0450745c32f64040a638b00398ffea0fa58f2bc6071400f`, UUID `5E115A03-7188-3FF6-8697-358248EA4949`. The separately verified Developer ID/runtime app has signed executable SHA-256 `310461ac8ebcb3489a845b4ed38c73c6f584ffb6bf4404721834b03234a5d84d` and the same UUID and text. Its actual fresh-profile N, consent, plan/Back and Enter check displayed the corrected hint, kept the saved file byte-exact and preserved nine relevant live domains; normal exit was zero. Root verified all 476 sealed hint payloads, the original 30 CUA records against their rollout bytes and the unchanged accepted 649-payload native journey. Ordinary tick advance between native observations is explicit.

The current native Windows MSVC release executable is 8,592,896 bytes, SHA-256 `4bb977a2eb62c7abda486af0a3965dcc410dc09ff2eee99221f8f683acb2d2b9`. Root verified the 148 actual source/Git blobs, 31 copied artifacts, toolchain and built/retained binary hashes after actual START. Its native Python win32 execution is distinct from WSL read-only auditing. Release execution and native Windows interactive/GPU acceptance remain unobserved.

The full native journey belongs to exact `bb5862b`; its unchanged World/save/transaction/render behavior is reused for current correction `c3a71e9`. The journey was not repeated or relabelled as current-source execution. T04 subsequently merged through PR 33 at main `8da5d64`, passed all six exact-main CI jobs and exact-version/revision Sonar with zero open issues, and was installed and published as v0.4.0-preview.1. The separate Trade Lesson Preview title/render/close smoke passed without creating a commander. Both anonymous downloads and extracted Mac Developer ID signature were verified; v0.1 and its matching tag were removed after durable receipt, leaving v0.4/v0.3/v0.2. Main and compiled `c3a71e9` differ only in three Markdown files, with the other 145 tracked files identical. This is not a main rebuild or a repeated full journey; memory, performance and notarization remain open.

Save v11 uses the explicit fuel-chain-v1 rules boundary; the unqualified earlier draft-v11 layout is not migrated. Supported v4-v10 readers and their exact original boundaries remain. T04 protected integration at main `8da5d64` and its authoritative exact-main Sonar passed, as recorded above. Cargo manifests/lock, dependencies, gates, geometry/assets and prior installed/public previews/profiles are unchanged by this slice. Full mission, fleet, live-player-hit, memory, performance, notarization and commercial acceptance remain open.

## Earlier integration and failure evidence

The qualified candidate joins the cockpit HUD, paid-missile equipment and durable Profile purchase/store/refit path across all nine fitted positions. Its composed regression suite passed on macOS, Linux and native Windows, including ninth-pylon display, cold continuation, publication refusal, compact warning/control visibility and controls-help state preservation. Actual signed Mac qualification exercised all five docked screens, paid modular equipment and missile purchases, same-item store/refit, save refusal and cold Continue. The full modular equipment catalogue remains incomplete; release gates remain pending as recorded above.

The candidate also joins the World-owned planet/sun provider and WGSL shading, complete retained projectile presentation and cockpit. The composed tests passed rather than inheriting the earlier isolated source-owner counts. Actual Mac testing exercised current-world planet presentation and four flight views. Profile cold-continuation tests compare the unchanged disk save and gameplay snapshots while rejecting pre-Continue fitting reviews and permitting review-authority rotation. These results do not establish new memory/FPS qualification, minimum compact native size, exact showroom Roll-label acceptance or native forced-skip/stale-review execution.

The composed HUD/docked/equipment candidate has now passed the platform and bounded native qualification recorded above. Full equipment, ship exchange, mining/salvage/bounties, fleet/NPC expansion and new missions remain open; those requirements are not implied by the bounded preview result.

The first whole review of `003a906` was **NOT CLEAR**. The corrected source removes a duplicate incoming-missile adapter, completes the two test contexts, distinguishes retained destroyed freight from usable cargo without inventing loot, and rejects celestial-obstructed NPC Pulse commands before beam/resource publication. Retained traffic beams use the same real planet/sun guard on load. One additional actual-scene component regression is authored **UNRUN**; it is not an actual flight witness. The complete source now has 76 additional authored cases, all **UNRUN**, pending delta review and owning qualification. Real NPC missile launch/emission producers remain open: the implemented missiles are player-owned, including genuine self-hit replay, and NPC attacks use Pulse beams.

Mac qualification of `75202c7` stopped at all-target compiler check with `E0308` in the legacy since-berth missile adapter: the iterator yields a reference and the callee requires the copied projectile value. The changed source dereferences that value and removes the unused traffic-test import. The failed run passed 40 Markdown checks, formatting and 88 Python tests; Rust tests, observer-example tests, Clippy, release and native gameplay remained **UNRUN**. The correction is pending same-slice review and owning compilation; it does not establish a cure.

The changed `3548c61` Mac run also stopped at all-target compiler check: a 1,000-tick test call exceeded its `u8` helper argument, and a desktop assertion still compared a typed missile target with a bare practice ID. The next source preserves all 1,000 simulated ticks through repeated one-tick calls and compares the exact typed practice target. The preceding `75202c7` compiler error was absent; no Rust tests, Clippy, release or native gates ran. Both failed snapshots and logs remain retained; changed compilation is still required.

The `42f599c` Mac run passed all-target compilation, 40 Markdown checks, formatting and 88 Python tests, then the core binary finished **223 PASS / 53 FAIL / 0 ignored** in 29.05 seconds. Desktop runtime tests, observer tests, Clippy, release, coverage and native gameplay did not run. The required mixed NPC Pulse/player-owned missile/berth case failed; the genuinely earned near-64-KiB atomic-refusal case passed within those 223 cases. MC1 and G3 own causal traffic/native-contact and missile corrections; Root is binding the existing corruption tests to the actual current save fields rather than old end-of-file offsets. All negative assertions remain, and no test is rebound to old source. These corrections are source development, pending one combined delta review and changed qualification.

Root has now serially joined MC1 `6c26863` traffic right-of-way/native aim, G3 `b4f3279` runtime and saved-history missile surface guidance, and Root `e449819` current-field corruption checks. One generalized native triangle selector supplies the unchanged missile wrapper and the planar NPC wrapper; both G3 geometry regressions remain alongside MC1's planar tests. Only G3's private content marker changes in the newer Root persistence implementation. All original source geometry, collision predicates, resource/proof limits and negative assertions remain. The combined source has 286 core test attributes plus 169 desktop and three observer example attributes: 458 static cases, including 86 authored since the public-main baseline. All ten newly added regression cases and the corrected suite are **UNRUN**. The source is pending one combined G2 delta review, then a changed owning qualification; this is not a passing or playable result.

The actual `2b7b350` Mac core run finished **282 PASS / 4 FAIL / 0 ignored** in 29.48 seconds after all-target compilation, 40 Markdown checks, formatting and 88 Python tests passed. The 49 other previously failing names passed on this changed source. Desktop runtime, observer examples, Clippy, release, coverage and native gameplay were unrun. Remaining failures were a later owned missile self-hit instead of the target NPC, an empty-origin capacity-negative contact fixture, the mixed journey station approach, and attempting to encode current physical traffic as v4. G3 owns the first three corrections. The Root legacy case now retains the complete current default paid/hot scenario, asserts v4 conversion refusal without lost NPCs, checks current cold continuation, then separately exercises a genuine v4 opening through the same current public paid route and original legacy-reader assertions. It does not erase physical traffic or run old source. Corrected source remains **UNRUN**, pending one complete combined delta review and owning qualification.

The `db457aa` Mac qualification stopped during all-target compiler check with `E0433`: the new legacy conversion refusal assertion used `SaveError` outside its import scope. The correction qualifies the existing error as `crate::save::SaveError`; the exact rejection assertion and all fixtures remain unchanged. Forty Markdown checks, formatting and 88 Python tests passed before compilation stopped. Rust tests, examples, Clippy, release and native gameplay were unrun. This compiler failure is separate from the previously tested `2b7b350` 282/4 result.

## NPC interception and return-route fixture correction

Exact `4e83640999fb890de6af27d2081a7fde298818b6`, tree `9978a442b6b5ab19ee2854511e3bc4d5bb0eb322`, reported **284 core cases passed and two failed** out of 286 in 29.56 seconds. All-target compilation, 40 Markdown files, formatting and 88 Python cases passed; desktop/example tests, Clippy, release and native gameplay remained unrun. The retained 50465-byte raw log has SHA-256 `33df65c56b10c18eed0c8fa159b3ff1ab2dc8a297fb941a3a21950e239472004`. The full-proof negative and Root's legacy-reader case now passed. The remaining failures were the seven-round pilot exhausting its 12000-tick pursuit and the mixed return actually meeting an NPC body on its lateral path.

The current fixture source waits for real speed matching before launch, leads the observed trader velocity through turns and regulates a 600-unit stand-off. It retains the 900-unit launch distance, 0.995 bearing alignment, 12000 pursuit and 500 finish bounds. The return pilot plans planar waypoints around actual live and destroyed bodies, checks each leg as traffic moves, and uses ordinary yaw/throttle/brake commands with a no-refusal assertion on every physical step. It stages at X=0/Z=350, then retains the original physical docking helper. A single 30000-step route budget is bounded by the old per-axis helper limit. No actor is removed and no production code or collision/resource/save rule changes. No tests are added or skipped; all original regression assertions remain. This source is uncompiled and unrun pending Root's exact join, whole-delta review and changed execution.

### NPC qualification: strict Clippy correction

Exact `3a53949719267cd1717da71a9b8c001a13b49fdf` Mac qualification passed
286 core and 169 desktop tests (455 top-level cases), including both previously
failing pilot journeys. Nested cold-process summaries are not additional cases.
The 88 Python tests, 40 Markdown files, formatting and all-target check passed.
Strict Clippy then stopped qualification with six unique diagnostics.

The following source correction only collapses four nested conditions into
short-circuit let chains, replaces an unsigned modulo predicate with
`is_multiple_of(4)`, and moves an unchanged test module after the existing v13
fixture helper. No assertion, collision rule, resource or save behavior, lint
setting or gate is weakened. The corrected source is uncompiled and untested
until independent delta review and owning execution. Three observer example
cases, release build, coverage, signing and native gameplay remain unrun.
There is no new qualified preview or full 1337 parity claim.

## Exact native ray endpoint consistency

The `3a53949` Mac run passed 286 core and 169 desktop Rust cases; current `75a88c0` repeated those 455 passes and cleared the six core Clippy findings before a separately owned desktop renderer finding. Linux `3a53949` reported 285 core passes and one failure in 113.85 seconds. The retained 50189-byte raw Linux log has SHA-256 `b6e3851d39beede87e4c00e575ebaac235b96fe7ab0cdca5ecb16867d56538dd`. Exact `npc/tests.rs:103` is the cold helper's `save_bytes`, not the launch API. Its shared error string does not identify the failed NPC validation guard, projectile, tick or floating values. That actual Linux cause remains **UNKNOWN**.

Independent source arithmetic established a concrete separate consistency defect: movement used a once-normalized direction, but native contact normalized it again and stored a point from that second ray. Those endpoints need not be bit-identical. A frozen rational native-triangle/IEEE binary64 example records different endpoint bits before SUT evaluation. The current source uses the same native ray endpoint for new NPC motion, native receipts and replay; NPC replay also uses that same ray for station/player obstruction and struck facing. Exact receipt/endpoint comparisons remain. Qualified practice histories retain their original calculation and qualified 4-11/13 content boundaries. The private format-15 NPC rules marker changes without payload fields or migration. Two new regressions are authored **UNRUN**, and the original seven-round case now checks native endpoint/receipt equality before each cold save. No source tolerance, physical volume, resource, capacity or pilot assertion is weakened. Root owns the renderer-only let-chain correction; this branch does not edit it. Corrected compiler/tests/Clippy/native/platform results remain unmeasured.

### Combined endpoint and renderer correction

Root composes the canonical NPC ray correction with the equivalent renderer
let-chain fix from the actual Mac `75a88c0` Clippy failure. That Mac run passed
455 workspace Rust tests and 88 Python tests, then failed desktop Clippy;
observer, release and native acceptance remained unrun. Both Dell platforms
failed the earlier seven-round cold checked-save case after 285 passing core
tests. The actual rejecting guard and values remain unknown.

The independent endpoint counterexample proves a source consistency defect,
not the missing Dell state or a tested cure. All composed tests, compiler,
Clippy, release and native validation remain pending on this exact correction.
Qualified previews follow actual validation; full original 1337 visual and
gameplay parity remains an explicit requirement.

## XYZZY core author packet (unqualified)

The [explicit XYZZY core](XYZZY.md) is authored on exact e1cc86b. Twenty-five new Rust cases remain unrun. It adds actual front Naval, Advanced Navigation, Elite Energy, Fuel Scoops fitting, cargo bay, finite missiles and accounted fuel supply with distinct secret provenance. Host composition and exact joined review/compiler/native acceptance are outstanding; no published-preview claim follows from this source packet. See the [36-action inventory](XYZZY-ACTIONS.json) for remaining dependencies.

The Help candidate now lists mission details and flight-lesson review/cancel/details in both the station HUD and flight popups. Its retained minimum-window regression checks the concise HUD hint, all those popup controls, complete card text, bounded rendering and unchanged saved state through docked, launch and all four flight views. The regression passed on the qualified Mac source; minimum-size native resizing remains unobserved.

## Preview 8 local installation

The exact public Mac wrapper is installed side-by-side at `/Users/sclarke/Applications/Meridian Preview 8/Meridian EMP Sonar Preview.app`. All 474 published logical files and modes, including the 454 app files and stapled ticket, were independently verified after installation. Strict signature verification, ticket validation and Gatekeeper passed. Installation did not launch the game or alter the prior preview or known task profile. Existing source-bound native evidence carries by exact byte identity; this adds installation acceptance only.

## Flight computer development

Route previews use the station profit scan’s finite wallet, stock, receiving capacity and cargo limits. Trade profit uses current quotes before fuel costs. Each leg is priced independently from the current wallet and hold. The best cargo-sale estimate shows what the existing unreserved cargo can earn at a single stop.

The development branch retains the XYZZY menu selection after a successful save. A failed save retains the confirmation for retry or cancellation. The secret cargo-bay receipt now validates independently of the local shop offer. Native preview qualification is pending.

## Stock ECM candidate (source only)

The [stock E.C.M. equipment and manual field candidate](STOCK-ECM.md) adds paid or guarded fitting, the actual shared energy debit and 32-tick field, durable manual termination of local standard projectiles (including player rounds), cold time-only cooldown and desktop controls. The automatic setting is retained intent only. Current NPC combat uses Pulse and does not produce incoming hostile missiles; incoming defence, automatic activation and full playable ECM acceptance remain open. A player round proves only the manual local effect. No Rust or native preview result is yet claimed for this source.

The separate combined preview candidate retains the passenger cabin and clue journal source, the Medusa Showroom, solar fuel and the manual ECM field. Its added regression cases cover paid cabins and ECM through cold Continue and passenger delivery, and a paid solar collection save with a cabin and all three ordinary utility mounts occupied. Historical passenger admission counts the fitted ECM mount; historical MAX Fuel Storage requires ECM to have been stored at its actual opening revision, even if it is installed again later. Combined native qualification is pending.
