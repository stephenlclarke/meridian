# Finite NPC traffic

The [shipyard catalogue](FLEET-PROGRESSION.md) groups designs by mission. A ship’s pilot determines its behaviour. A Peregrine may carry goods or attack a trader.

## Combat saves

For consecutive pulses between the same NPC ships on the same shield, the save keeps the first and latest contacts and a count of intervening hits. Both simulation clocks must advance at the exact firing interval. The game still checks each collision during flight. On load, it checks the retained contact geometry and uses the pulse times to validate energy, heat and damage. Player hits, missile evidence and wreck contacts retain their own records.

Traffic, damage and combat records have a separate allowance in the same atomic save. The former 128-contact limit no longer stops fire. The game extends the counters as the fight grows and checks the stored hits against the original geometry and resource costs on load.

The 128 MiB combat allowance reserves space for all traffic slots, including police launches. It also reserves space for delayed missile hits, EMP recovery and two dockings with an ECM launch between them. The game also limits compressed NPC and player beam records against ships to 524,288 pulses after expansion. If an automatic salvo would exceed either limit, the game advances the same flight tick without that salvo. Neither side spends energy or takes damage from the discarded shots. When several patrol fighters fire together, the game checks whether the commander was alive at the start of the volley, after missile impacts.

## Local flights

| Pilot | Source | Behaviour |
| --- | --- | --- |
| Trader | Peregrine Mk V, Okapi, Wisent, Tapir Shuttle or an eligible mission design | Buys a finite manifest and flies a local circuit. A sale needs physical station entry. |
| Pirate | Peregrine Mk V, Jackal or an eligible raider | Pursues cargo, fires at exposed targets and retreats when badly damaged. |
| Police | Two Kite Interceptors for a player attack. T03 unlocks a Sparrowhawk or Serval Fighter on the wing. | Responds to recorded attacks using normal movement, beam, damage and save rules. |
| Visitor | Miner, bounty hunter or civilian | Flies a separate route. Mining work and bounty settlement remain pending. |

Alien and AI construct populations still require their own controllers. See [traffic sources](TRAFFIC-SOURCES.json) for the original role definitions.

Avenor and Renas can each admit one trader after 480 active ticks and one pirate after 900 ticks. A quarter of the seeded routes request a pirate. The two ports keep a Peregrine available for identification. A busier traffic pattern can add a visitor after 2,700 active ticks. Lareria supports visitors and station defence. Each of the three stations reserves two police slots. The total limit is 13 lifetime actors. An occupied launch area delays admission. Completed and destroyed actors retain their identities.

## Station defence

An attack on a station or innocent traffic, or a recorded occupied-salvage crime, can send two fighters after the commander. A pirate raid alone calls for one Kite unless the commander has unlocked reinforcements. Police respond to local pirate attacks when the commander is within 6 km of the station and the raider is within 10 km. An engagement outside the area can come into range later. A blocked exit delays launch. Course protection can suspend traffic.

Police accelerate from rest inside the docking bay. Each fighter flies straight through the opening before it turns or fires. A reinforcement waits for space to launch. The fighters split left and right. Each lines up its nose laser, fires when the path is clear, banks past the ship and turns for another run. They turn away from each other on crossing paths and fly wider passes around wrecks. A fighter protecting a civilian keeps its distance from the pirate. They need a clear shot within 6 km. A hit consumes energy and can damage shields or hull. Sightings alone never authorise fire. There is no automatic fine or kill award.

World retains the hull selected at birth. The scanner, camera, collision and beam tests use the same identity and pose. New hulls use their native triangles and colours. The save keeps the original traffic layout until it needs extra slots, a new hull or the third station clock. Continue restores the patrol and its damage records.

## Authored traffic/economy policy

The limited local planar circuit, its waypoints and birth schedule/chance are new Meridian design. They are not claims of exact L337 ambient-director timing, government-dependent distribution, full three-dimensional pilot parity or recorded intersystem travel. The source role, native units, finite custody, tactics and resource requirements inform them.

Each trading pilot begins with a finite **120,000 credit-tenths** pilot bank. This is new authored NPC birth stock, distinct from CommanderAccount, not a player cash/tool grant or a claim of historical earnings. Its deterministic manifest selects one of the eleven source civilian commodities and one through twelve native units. The sole actual station market must supply and charge the entire manifest before the launch actor is born. Payment, bank, stock and body are staged together; no partial purchase, restock or unlimited warehouse exists.

The local circuit uses actual SH025 acceleration/yaw/speed bounds, native station sweep/entry checks and a conservative envelope derived from the real hull radius for player/peer clearance. A reserved arrival volume keeps the existing real jump arrival clear. Movement and all simultaneous peer paths are resolved before any return sale. A trader may sell only after a retained before/after native aperture-entry receipt passes; a remote position, completed flag or balanced money fields cannot substitute for that receipt. It then remains berthed, with its original lifetime identity, and cannot repeat the loop or regenerate money/stock.

NPC transactions change real finite market stock and their own pilot bank/cargo. Player purchase/sale/payment/revision counters retain their existing meanings; CommanderAccount remains the sole player wallet/inventory. Joint save validation includes the separate actual NPC flows in each station's stock conservation, while player held quantities and receipts remain independent. Destroyed manifest units remain accounted as lost aboard that retained body and are not usable cargo or newly granted salvage pods. No kill award, mission reward, scoop, rescue or loot producer is invented.

Birth and completed-sale world ticks retain flow prefixes. T04 stock validation reconstructs actual stock at its original plan/trade time even when later NPC purchases or sales change today's market. Its identified tonne, fuel, cash and receiving receipts remain unchanged. G02's eight original goods IDs and once-only reward remain separate; NPC ordinary Machinery cannot replace them. Active lesson/freight protection suppresses NPC simulation rather than waiving any existing reservation or receipt guard.

## Beams, damage and security

Pirates pursue actual live cargo carriers, flee at less than one-quarter hull energy and never derive contact from an AI intent or UI target. Civilian flight reacts to actual recorded aggression. NPCs have explicitly generated standard front Pulse stock and their own SH025 energy/shields/heat/cooldown. The reference capacities are 380 energy and 300 per shield, with 4.2/1.8 recharge per second. Actual fire spends one energy/ten heat, requires opening heat at most 230 and 18 ticks between discharges. A Pulse hit deals 15 units through the actual struck facing before hull energy. These are project simulation units, not asserted SI calibration or newly qualified mass properties.

Each actor’s native mesh supplies first-contact rays. Station, player, peers and current missile/celestial occlusion can suppress an NPC shot. A shot is retained only after its actual surface query succeeds, with typed source/victim IDs, world/local ticks, origin, direction, struck pose, point and facing. Shield absorption, energy spending/recharge, heat/cooling and overkill conserve against the bounded hit history. Multiple fighters may hit on the same tick. A second contact from the same attacker on that tick is invalid.

The player's real fitted front Pulse can hit the actual nearest NPC surface through the existing World first-contact/resource path. Its actual item/emission is bound before candidate NPC damage commits with the discharge. Stale, paused, invalid-input and failed admission paths preserve live bytes. Active T02 NPC firing is explicitly refused until its ordinary-actor incident receipt is integrated; NPCs are never relabelled as a station to fabricate that proof.

## Earlier qualification records

The following sections describe the previous SH025-only build.

### Incoming player damage source join

Root composed MC1 `159c576` exact core/provenance afterimages onto the renderer/scanner/host branch. The passing suites include sixteen incoming-damage core cases: eight exact resource replay/capacity cases, five native/source/resource cases and three actual public cargo-pilot/cold/T02 cases. NPC Pulse contacts have their own actual attacker/player-hull/visit, poses, point/facing, world/local/physical clocks and retained peer/missile scene. One player reducer and exact replay merge genuine missile impacts, NPC hits, real player Pulse spends and physical berth resets. The shared resource journal uses nine bytes per admitted event within the unchanged 64 KiB ordinary save-base limit. Existing and incoming NPC beams share the 128-receipt bound; candidate capacity checks precede coupled publication and no admitted proof is discarded. G3 `9cae3a8` reciprocal missiles are joined into this same chronology and bound. The actual missile phase receives the old traffic, NPC movement/fire advances its already damaged candidate, and World publishes once.

Presentation consumes the genuine `last_player_hit` segment. The latest incoming hit stays visible for 15 ticks (a quarter of a second), with a bright core, red edges and a flash near the impact. Other traffic beams last five ticks. Only the latest traffic beam is shown, with incoming fire taking priority on a tie. This display tie rule changes no simulation receipt or event ordering. It uses the recorded source position and contact point rather than the current player pose or a fabricated NPC victim. A separate player Pulse stays visible when its duplicate traffic segment was not selected. Three passing joined renderer cases cover a real public cargo-pilot hit, retained endpoints/expiry, duplicate selection and malformed-segment rollback.

Active T02 remains frozen/refused because its existing consenting-player incident/quiet codecs cannot represent an NPC attacker. No station alias, police hull, fine, bounty or T02 result is invented. Historical native contact scenes, source resources and exact event arithmetic are checked; complete historical player/NPC/homing trajectories and authentication against full save rewriting are not claimed. The current compiler/source review and bounded visible/cold qualification passed; measured runtime headroom remains unqualified.

### Combined lock controls and mandatory joined cases

8 retains the real practice-beacon cycle when those beacons are present; otherwise it cycles actual live ship contacts and clear. 9 arm/safe, = fire and - safe/unlock continue through World, using typed `NpcId` targets rather than beacon aliases. The HUD lock indicator and text show the actual `npc_lock`. Dead, berthed or otherwise missing targets clear the lock before publication after missiles, NPC fire/movement or player Pulse. Three passing session cases cover actual contact cycling/arm/cold/safe state, paused refusal and absence without an alias or ammunition grant.

Two passing whole-join tests cover actual composed histories. One builds an actual paid cargo pilot history with incoming NPC Pulse, a player Pulse, five finite owned missiles against the real pirate and physical berth reset, retaining resources/receipts across public cold loads. The other grows a semantically valid journal through actual public discharges, then uses a cold copy and genuine practice launch to reach a launch-admitted but next-scene-refused whole-save boundary. It requires exact live-byte preservation on the expected capacity error, with no synthetic journal padding or invalid-save authority. Their automated success does not substitute for distinct native observations.

The composed prospective capacity check includes encoded missile motion/loss/interception scene growth even when no new NPC hit or journal event appears. The original qualification used a shared 64 KiB envelope and a 128-contact limit. The current limits are in [Combat saves](#combat-saves). The joined review, automated gates and bounded native Save/Quit/cold Continue qualification passed; protected-main quality and release verification remain pending.

### Host continuity

The development host uses a separate `Meridian Traffic Development/saves` default on macOS and Windows, and `meridian-traffic-development/saves` on Linux. An explicit `--save-dir PATH` remains exact. No existing preview/default profile is searched, copied or migrated. The final packaged namespace will be bound to the qualified combined source before release.

Three passing host cases cover a genuine Profile launch/flight/paid trader birth followed by Save/Quit and a fresh child-process Continue, its isolated child check, and a real writer refusal preserving the live traffic, market and previous save. They use only temporary test slots and public flight commands. They do not supply actor poses, cargo, damage or stock and do not establish native gameplay acceptance. The child compares continued deterministic traffic/market evolution against the same public saved World loader, while separately checking the existing slot is unchanged until explicit quit.

### Read-only qualification observer

`cargo run --locked -p meridian-desktop --example inspect_commander -- COMMANDER_FILE` builds the host-side observer in the assigned compiler lane. Run the retained observer from that exact qualified source against an isolated qualification checkpoint. It opens the named file read-only, enforces the file format's byte bound and uses the public World decoder. First flight lesson publications pass through the existing Lua envelope decoder, which validates the original native save before inspection. The observer reads only the named file. It prints the actual saved format and public flight, account, all seventeen native commodity quantities/reservations and available docked quotes, equipment, resource, missile, traffic, lesson and mission projections. Unavailable public quotes remain `None`; the observer never moves the commander to expose a market. Debug text is evidence for that exact source, not a stable import format or a binary-identical reserialization claim; the public loader still performs its normal review-authority transition in memory.

Three observer tests are covered by the passing exact-source suites. They cover genuine public-decoder output with unchanged input/directory, checksum-corrupt refusal with unchanged bytes, and over-bound/truncated refusal. The exact qualified observer was compiled and used only on isolated qualification checkpoints, not real player profiles. Core retains no filesystem or window dependency; this example is a desktop host target. The distinct real-app cold Continue evidence is recorded above.

### Persistence and qualification

The combined source writes private format **15**, appending bounded complete traffic, distinct player and missile contacts, retained native scenes and the one player resource journal under the combined traffic rules/content boundary. The unqualified draft14 layouts are refused. Root has joined the actual desktop profile namespace and read-only public-decoder observer; this is a development source boundary, not migration or published compatibility for a draft. Prior explicit readers for versions 4 through 11 and 13 keep their existing content boundary and absent traffic state; the previously unsupported private version 12 is not invented as a compatible reader. An older Continue never manufactures fresh NPCs, cargo, cash or a new encounter. No owned player profile was read or migrated here.

Load checks source/profile/system/slot identity, valid finite pose and separation, legal phase/source combinations, generated bank/manifest arithmetic, retained native entry, actual market flows, resource/damage conservation, historical native ray contacts and bounded proof lengths. Invalid/corrupt/current-format restores refuse before replacing live World. These are semantic checks and corruption detection, not authentication against rewriting an entire save and checksum. Existing max-save and history bounds stay in force; proof capacity is not silently increased.

Nine new component tests cover all seven gates, deterministic paid birth/stock, blocked/no-stock/celestial admission, exact native beam and continuous clearance, resources and malformed IDs/bank/damage/codec size, historical flow prefixes/legacy absence, counterfeit balanced remote sale refusal and real-contact beam obstruction. Seven World tests use public flight/aim/commerce commands for source birth and cold identity, native return/sale/no respawn, piracy/security refusal, actual player Pulse debit/hit, old v13 absence and failed restore, paused/stale/invalid-input byte conservation, and original completed T04 stock receipts after an NPC purchase. Direct edits are labelled negative/arithmetic fixtures; public positives grant no cash, cargo, pose or tool. All sixteen are included in the passing exact-source suites.

Whole-source review, owned compilation/tests/Clippy/release and bounded actual Metal qualification have passed on `bd506f9`. Required exact-main CI/Sonar and new signed/extracted/download verification remain separate release gates. Frame/memory/performance and complete original 1337 parity remain open. Historical source handoffs and failed runs remain in Git history and immutable evidence; later passes do not reinterpret earlier failures or create the missing roles.
