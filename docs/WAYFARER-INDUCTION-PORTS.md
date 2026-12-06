# Flying the Wayfarer Exchange itinerary

The docked chart includes five Galaxy 1 destinations from the original Wayfarer Exchange itinerary. Select the next system, review the single jump, launch and press **J**. Enter the main orbital through its docking aperture to register the visit.

| Destination | System ID | Connecting ports in the authored itinerary |
| --- | --- | --- |
| Navidor | G01-S164 | Avenor, Renas, Enmadan, Enlirin, Lareria and Enron |
| Enmadan | G01-S000 | Navidor, Renas, Lareria and Enron |
| Enlirin | G01-S162 | Navidor |
| Cevilis | G01-S211 | Lareria |
| Enron | G01-S190 | Enmadan and Navidor |

From Avenor, fly to Renas and then Navidor. Return through Enmadan to Renas. Reach Enlirin through Navidor and use Navidor again for the onward journey to Lareria. Make the return trip from Lareria to Cevilis before flying to Enmadan and Enron. Return to Avenor through Navidor.

Check the fuel for each leg. The itinerary assumes a 9 LY drive with adequate fuel. Fitted Fuel Scoops can supply a later leg through shallow passes near the sun. Leave the corona and let the cabin cool before starting a jump.

The original mission specifies separate receivers, cargo custody, utility work, charter signatures and accreditation. This change adds the pilot destinations to the development chart. [Original C08 route and receiving contract](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/docs/meridian/missions/gameplay/C08-WAYFARER-EXCHANGE.md)

## Reviewing Senn’s admission criteria

In a private build with the original induction pack, open Commander at Avenor and press **W** to review Senn’s commission. Senn requires a completed ordinary freight delivery or an actual commodity sale and one free tonne. Buying goods and visiting Renas do not satisfy the trade requirement. Press **Enter** to accept after reading the terms. **Escape** leaves the commission open. The desk saves the commissioning berth and qualifying trade. A failed save leaves the offer open. Returning to the desk or continuing the commander preserves a single commission.

For internal source qualification, use the original development pack from commit `a11fe16924d87d06021816f9037952afcbac08db`. Set `MERIDIAN_C08_DEVELOPMENT_PACK` to the absolute directory `Sources/L337Core/Resources/ScriptPacks/l337-wayfarer-induction` in that checkout. Build with `--features meridian-core/private-c08-development`. The build verifies the manifest and Lua module against their original SHA-256 values. The normal build omits this development offer. Commercial access to The Wayfarer Union requires separate publisher ownership evidence.
