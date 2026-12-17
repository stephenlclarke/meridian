# C03 The Hollow Manifest

Freight auditor Nia Toren investigates two paid claims for the same machinery crate after both captains report it missing. The commander follows the original seals and register, escorts surviving crew to care, and helps the parties resolve the disputed claims.

## Trade lead

At a supported station open Market with **4**, buy an affordable commodity and complete a normal sale, then press **0** to return to Commander Details. The lead names Narargan in Galaxy 2. Continue restores the lead from the same commander's replay-validated market history. An ordinary sale during a flight lesson can qualify through its same station-market receipt. Purchases, fuel, mission settlements and receipt previews confer no eligibility. Only the ordinary sale changes the wallet. The lead conveys no commission, cargo, entitlement or clue.

The branch starts from the Galaxy 1 release catalogue. Narargan becomes a playable commission when native travel reaches Galaxy 2, the actual Narargan primary station admits the player's ship and the current profile can commit a valid mission review. The original admission gate is one genuine commodity sale, with no score, rank or prior mission requirement. Toren opens the case without granting equipment, money or evidence.

## Route and acceptance

The authored itinerary uses Galaxy 2 systems. Distances in this table are light-years. Durenran's out-and-back legs total 13.744 LY, so a ship with a stock 13 LY tank needs a genuine refuel.

| Stage | Place | Required evidence or action |
| --- | --- | --- |
| 1 | Narargan S120 | Accept Toren's commission at a physical main berth after the ordinary commodity sale. |
| 2 | Garrivek S113, 1.856 LY | Observe the two consenting original SH018 Onager freighters. Track each ship and its own visible relief from a real cockpit ray. |
| 3 | Torenran S027, 3.734 LY | Marek Iven compares the two originals. Receive the specific one-tonne lab kit in available hold space. |
| 4 | Haldator S182, 3.608 LY | Record three explicit wake scans using the fitted forward targeting equipment and original kit. Require a 2° cone and a 250–1,500 m surface hit for each scan. |
| 5 | Durenran S034, 6.872 LY | Read, compare and recover the actual register in that order. Require a 50–150 m surface hit, a 2° cone and relative speed at or below 1 m/s. |
| 6 | Haldator S182, 6.872 LY | Escort the occupied Saiga and prove reception of the surviving original crew into the station ward. |
| 7 | Haldator ward | Obtain separate ward permission to transfer the original crew log into the original lab kit. |
| 8 | Garrivek S113, 4.126 LY | Reconstruct from both seals, the original register, the permitted log and the actual care record. |
| 9 | Torenran S027, 3.734 LY | Preserve the actual evidence and file the chosen publication or tribunal remedy. |
| 10 | Narargan S120, 1.883 LY | Return the original evidence and kit. Receive 5,600 CR and `manifest-hidden-imprint` once, after actual resolution of the claims. |

The first scene requires two separate consent records and live freighters. The authored route uses a point 8,000 m outside Garrivek's main station on the station-to-planet axis, lateral offsets of ±2,000 m and two 500 m legs at 5 m/s with 5 m arrival tolerance. Resolve the exact relief from the authored SH018 face geometry. Both surfaces must be visible from 250–1,500 m for their respective readings. Salvage, damage and EMP events cannot supply a consent or seal reading.

The rescue needs an actual SH029 Okapi and an occupied SH061 Saiga. The Saiga needs two operator places and a Standard Cabin for four more awake crew, with five tonnes and one equipment slot committed. The commander's ship escorts the launch. The ward must be powered, have finite available capacity and record the original identities. Fit the native Saiga for its loaded mass, centre of mass, inertia, power, life support and berth clearance. The legacy 1,720-face collision mesh exceeds the native 512-face limit and needs a qualified replacement.

The legacy runtime join names four missing issuance paths. The ward log read, institution custody receipt, final evidence intake and actual claim resolution each require a living World event tied to the exact case and original objects. Receiving a station name, a cloned report or a manually created receipt cannot resolve the audit. Free continuity investigation is a separate product route and cannot pay the audit fee or rewrite its outcome. The original paid catalogue offer is `meridian.campaign.truth-for-sale`; catalogue ownership is a separate gate from the trade lead.

## Sources and limits

- The authored [C03 definition](https://github.com/stephenlclarke/l337/blob/c70110b292077588a0855fb48127adfb1b611c9d/docs/meridian/missions/definitions/hollow-manifest.json) is Git blob `832b26e347f9f203977294ce020ee3de19c1ff7d` and SHA-256 `82d8567a390bdd82b68a08430b071da84696e07e6b1d5a027f3ee5690e065e2a`.
- The [early motion source](https://github.com/stephenlclarke/l337/commit/1b3afde09f5449257cb5b75631f11bc946f12f04) records the opening and closing positions of each real actor within an admitted step, with elapsed time above zero and at most 0.1 seconds. Continuous visibility between those positions requires its own evidence.
- The [legacy player route](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/docs/meridian/missions/gameplay/C03-HOLLOW-MANIFEST.md) and [runtime join](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/docs/meridian/missions/implementation/HOLLOW-MANIFEST-RUNTIME-JOIN.md) record the ten-stage order and the unissued `NativeC03WardLogReadWitness`, `NativeC03CaseOfficeReceipt`, `NativeC03EvidenceIntakeReceipt` and `NativeC03CaseResolutionWitness`.
- The [Rust catalogue](../../../crates/meridian-core/src/navigation.rs) contains all eight original galaxies. Ordinary cross-galaxy travel remains gated. The trade lead is the first playable prerequisite. The physical commission and terminal require the additional runtime paths above.
