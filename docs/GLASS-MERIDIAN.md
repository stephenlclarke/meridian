# The Glass Meridian

Captain Elara Venn investigates three near-collisions on a clinic freight lane. This is the original nine-stage commission, `l337.glass-meridian`. The commission starts at Avenor and has two endings. Either ending pays 4,800 CR once.

| Stage | Player action | Evidence carried into the next stage |
| --- | --- | --- |
| Accept | Review and confirm at Venn's living Avenor main orbital, with a writable commander save. | Three distinct systems in the commander's main-station history and two distinct ship types identified with fitted Identification targeting. The commission binds the actual berth, carrier and fitting to its original reservation case. |
| Compare clocks | At Renas, select each certified beacon in either order. Keep it in front, within 2°, at 250–1,500 units from its surface, with clear nearest-hit sight for 12 continuous simulation seconds. | Two readings from different clock lineages. Pause freezes time. Interruption or Continue discards unfinished dwell. |
| Recover surveyor | At Navidor, approach the detached recorder 80 m to starboard of the disabled SH026 Harrier. Use the fitted underside scoop at up to 15 m/s relative speed. | The same 8 kg recorder in protected custody. Changing visits cannot replace it. |
| Audit reservations | Present the readings and held recorder to Captain Orin Sorel at Enmadan's living orbital. Review and confirm the reconciliation. | One slot and certificate, two separate 500-unit customer payments, a 60 s offset and a 30 s overlap. The commander retains the recorder. |
| Recover standard | Use fitted Fuel Scoops to clear the derelict Enlirin cradle and recover its 1,000 kg timing standard. | The hold accounts for 1,008 kg of protected property. Loss of the original standard prevents installation. |
| Rebuild lane | At Lareria, review and arm each relay face. Work for 20 qualified seconds per face at 50–150 m, within 2° and at up to 1 m/s relative speed. | Three distinct relay receipts, clear hull and sight, qualified work retained, same standard installed once. |
| Escort clinic | Confirm the registered SH026 tender and consenting pilot at the Lareria cradle. Cover its exit, remain within 1,500 m, and escort it to the living main orbital. | Actual receiving of the same living hull and pilot. Loss stays recorded. Only the unused registered pair can replace a failed escort. |
| Release evidence | Return to Venn at Avenor. Confirm either the full public safety report or the complete ledger for crew arbitration. | One durable disposition. Both choices retain the full evidence and pay zero. |
| Close case | Confirm archive receiving at Venn's living berth after the clinic arrival and disposition. | Atomically archive the original 8 kg recorder, issue the regional record and commendation, pay 4,800 CR and retain one `meridian-offset` clue through Continue. |

The original records a main station when its living body loads into the physical scene. Its admission check counts distinct systems in that history. It does not require three station transactions. The identification producer checks a selected, visible, eligible catalogue actor, fitted Identification targeting or better, the native perception range and nearest-hit sight. Traffic encounters and Showroom inspections alone cannot qualify.

The mission log displays distinct main-orbital visits and ship types identified. The first three distinct visits can be earned by flying from Avenor to Renas and on to Navidor. A new commander starts with Avenor recorded. Completed jumps load each destination station. Planning a route or starting a countdown leaves the count unchanged.

For identification, fit Identification targeting or better, select the ship and bring its hull into the front viewport. Stay within 6,000 units with a clear sight line. Ordinary SH025 traffic and the registered Renas SH001 Mule have separate catalogue identities. The Mule appears on the first departure after completing the original Renas freight job. A successful observation saves automatically and remains in the mission log when the ship leaves. New observations store the front viewport dimensions. Earlier saves retain their original observation and unknown window width. Continue checks the detailed hull against the front depth and vertical limits, the paid fit, range and unobstructed sight line.

At Avenor main orbital, open Commander Details and press **V** to review Venn’s commission. **B** closes the terms. **Enter** accepts them and records the case in the commander save. The two customers each pay 500 units into the contractor’s books. The commander’s credits stay unchanged. The commission uses one of the 128 retained mission records. All three active service slots remain available.

**Existing careers.** If you missed the Mule, identify two different ship types in ordinary traffic. Use **Tab** to select each ship. Two ships of the same type only count once. Your earlier observations still count.

## Flying the route

Fit Fuel Scoops before leaving for Navidor and keep two tonnes free. Each protected item reserves a whole tonne until handed over or installed. Refuel at stations or scoop fuel between legs.

1. At Renas, select each clock with **Tab**. Hold it in the front sight until its reading is saved. You can take the readings in either order.
2. Fly to Navidor. Approach the recorder from the side, clear of the disabled ship. The cockpit shows the target in metres right, up and forward. Aim for **R0 U−45 F55** at 15 m/s or less. Keep the ship steady so the scoop passes below the nose.
3. Dock at Enmadan. In Commander Details, press **V** to review Sorel’s audit and **Enter** to confirm. Return via Navidor to Enlirin. Approach through the open side of the cradle and scoop the standard. Keep clear of its supports.
4. Return via Navidor to Lareria. Approach each relay from the positive Z side. Stop about 100 m from its marked face. Select it with **Tab**, press **Enter** to review and **Enter** again to arm the repair. Hold your aim for 20 seconds. If you lose contact, select and arm the face again. Completed work is saved. Back away before flying to the next relay.
5. Select the clinic cradle within 1,500 m. Press **Enter** to review the pilot’s consent and again to launch. Stay close and keep the port clear. If the tender holds, close the distance. Wait for the tender to dock before you leave. Iria Neth and Daven Roh each have one registered ship.
6. Return via Renas to Avenor. Open Commander Details and press **V**. Choose **Left** for the public report or **Right** for crew arbitration. Press **Enter** to confirm. Press **V** again and **Enter** to hand over the recorder and receive payment.

Avoid firing at the mission equipment. Destruction of the original recorder or standard prevents completion. Reloading a save made after the loss does not replace the item.

## Verification

Run `bash tools/c01_journey.sh` on the Mac. Add `--release` to test the optimised build. The simulator starts with an eligible pre-commission save and earns the audit and return checkpoints through flight. It tests both decisions from the same return, failed writes, recorder loss, interrupted work, both clinic pilots, loss of both ships, payment and cold Continue. The desktop test opens the earned station saves and checks the menus separately.

The historical catalogue assigns the story to **Truth for Sale**. The frozen native commission has no product-entitlement check. The separately owned free continuity inquiry can produce the same clue and has its own intake and terminal. Acceptance for the story must follow the nine stages on the same career and verify each disposition on a separate career.

The frozen implementation is `a11fe16924d87d06021816f9037952afcbac08db`. The continuation also uses original revision `19a177e66093716928947f7246e0b664e4a6ad07`. The historical authored definition is at `c70110b292077588a0855fb48127adfb1b611c9d`. The inventory records their Git object identities and SHA-256 hashes. [Original source inventory](GLASS-MERIDIAN-SOURCES.json)
