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

The original mission specifies separate receivers, cargo custody, utility work, charter signatures and accreditation. [Original C08 route and receiving contract](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/docs/meridian/missions/gameplay/C08-WAYFARER-EXCHANGE.md)

## Reviewing Senn’s admission criteria

Open Commander at Avenor and press **W** to review Senn’s commission. Senn requires a completed ordinary freight delivery or an actual commodity sale and one free tonne. Buying goods and visiting Renas do not satisfy the trade requirement. Press **Enter** to accept after reading the terms. **Escape** leaves the commission open. The desk saves the commissioning berth and qualifying trade. A failed save leaves the offer open. Returning to the desk or continuing the commander preserves a single commission.

Every build verifies the four original packs in the repository. No additional installation is necessary. Run `bash tools/c08_journey.sh` to check both charters with scratch commanders. Add `--release` to test the optimised build.

## Carrying the original clinic sample

After Senn accepts the commission, dock at the Renas main orbital and press **W** in Commander. Check the Navidor destination and the one-tonne hold requirement. Press **Enter** to take custody. The sealed cooler starts with 1,800 seconds of flight. Pausing, reviewing the desk and cold Continue preserve the remaining allowance.

Dock at the Navidor main orbital with the original sample still usable. Review the handover and press **Enter**. The clinic takes the sample and releases its tonne in your hold. The next contact is the Enmadan workshop. This handover carries no independent payment. A spoiled sample is refused, and losing the carrier records a loss. The original Renas operator has one sample assigned to this commission. Cedamar’s ordinary clinic stock and payments are independent.

## Returning the failed workshop cassette

After the Navidor clinic records its receiving receipt, dock at Enmadan. At the Wayfarer desk (**W**), review the workshop’s one-tonne cassette. Its relay is open. Press **Enter** to take the original unit. Its identity and failed condition remain with your commander through Continue.

Fly to the Renas main orbital. The repair desk can restore continuity on that cassette and record its return to the Enmadan owner. **Enter** confirms both operations. **Escape** leaves the failed unit aboard. The owner receives one serviced unit and the hold regains one tonne. No fee is due at this stage. The next original contact is the Enlirin seed custodian.

## Borrowing the Enlirin vault key

After the repair at Renas, travel through Navidor and dock at Enlirin. Open Commander, press **W** and review the custodian’s loan. **Enter** takes the original one-tonne key. **Escape** leaves it at the desk. The custodian retains ownership. Continue preserves the loan and carrier loss records the original key as lost.

The intended receiver is the Lareria seed ark desk. The ark must deliver its own seed vault and crew before reception. Docking alone leaves the loan open. Confirm the return at the desk once the ark has berthed.

## Registering the original seed ark

With the key aboard, return to **W** at Enlirin. **Enter** reserves the custodian’s SH061 for the actual least-hop route to Lareria. The fit limits the route by both drives and the escort tank. The ark has 13 LY of fuel and a 9 LY drive. Its forty identified seed tonnes, six identified crew and 1,000 CR fuel escrow belong to the custodian. The commander keeps the key. Registration records the reservation and route before the flight.

## Departing with the ark

Launch from Enlirin after registration. The source encounter admits the Saiga in the station frame at the offset (10,000, 10,000, 3,000) metres once its local timer is ready and its hull clears the station, player and traffic. The desktop draws the 5,776-face detailed mesh. The 72 rounded support pieces define contact with the ship. Continue retains the same ark and its stock.

The archived script calls the ship Haflinger. Its 912-vertex, 1,720-face model agrees with the registered SH061 native archive. The registered name is Saiga. The separate 512-face flight candidate and 72-piece support envelope come from the SH061 qualification.

### Original service and current hull

On 30 October the native production matcher accepted the Haflinger service on L337 commit `4d0903d72683f3b031d5deafd74056301803d2f2`. The test compared the complete NPC definition, service digest and original model. The normal test report is in artifact `12981075257`, phase `1103987f-0f59-4ab3-b7cd-705f0b1a9f0e`. [Original native CI](https://github.com/stephenlclarke/l337/actions/runs/41048097616/job/124037909656)

The 3 November fleet revision `4e5352d0f161dc10d5ec7374e601fd3b2bb11d22` changed the expected profile to Saiga. Both revisions have the same service tree `50e7331bd87a41936cb9c3e1720f893836139a09`. The historical pack specifies 612 m/s, 270 energy and 3.2 recharge. The registered SH061 fit specifies 588.6 m/s, 310 energy and 3.6 recharge. Both specify a 12-second drive activation, 9 LY reach and 13 LY of fuel.

Meridian authenticates the original manifest, script and model and independently authenticates the SH061 contract and native export. This binding applies to the Enlirin ark. The source test compares the complete historical model with the registered native design, including geometry and appearance.

Once admitted at Enlirin, the ark can charge its fitted drive for its first quoted leg. It needs 12 uninterrupted seconds of armed flight clear of the pilot, station, other traffic and celestial mass locks. Pause freezes the charge and Continue restores it. Entering a mass lock clears the accumulated charge. Charging leaves the fuel, custodian escrow, crew and seed units aboard.

### Escort and receiving

Keep clear while the ark crosses its own opening. Follow it to Resaria using your own drive and fuel. Move off the arrival point, then keep clear of the station approach. The ark brakes and steers its loaded hull through the port. Resaria bills 6.6 CR to its custodian for the 3.3 LY needed to reach Lareria. The station launches it again after payment.

Follow the second passage to Lareria and clear the arrival point. Let the ark enter the port, then dock the ship carrying the original vault key at the same orbital. Open **W** to review the seed consignment. **Enter** transfers all forty seed tonnes and six crew to the receiving station, returns the one-tonne key and closes the custodian's fuel account. The remaining 993.4 CR returns to the custodian. The commander earns the receiving record here. Recorder recovery and accreditation are later stages.

If laser fire destroys the ark, return to the Enlirin main orbital in the ship carrying the original vault key. Press **W** to review the last reserve. **Esc** leaves the reserve at Enlirin. **Enter** returns the unused fuel funds to the custodian and registers a separate Saiga with 40 new seed tonnes, six new crew and 1,000 CR of its own. Launch again and repeat both legs through Resaria. If the reserve is lost, no third ark is available.

The original ark service keeps the supplier's fuel allocation and the custodian's funds separate. Its receiving board verifies the two physical contacts, the same carrier and the original cargo and crew before acknowledging the return. [Original supplier](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionArkSupplier.swift) · [Original receiving board](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionArkReceivingBoard.swift) · [Original reception and escrow closure](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionArkReception.swift)

### Recovering the Cevilis crew log

After Lareria records the return, fly to Cevilis with Fuel Scoops fitted and one tonne of free space. The disabled tender, the launch carrying two people and the small recorder appear near the main orbital. The tender is 60 km along the station’s X axis and 20 km along Y. The recorder is 100 m forward of the tender. The crew launch is 300 m to its side.

Approach the recorder slowly. Bring it below the nose, centred 45 m below and 55 m ahead of your ship. Keep the relative speed at or below 15 m/s, including movement of the scoop mouth as you turn. The fitted scoop collects the original unit and saves it in the hold. The two crew remain aboard their launch at this stage. [Original pickup](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionCrewLogPickup.swift)

Protect the two-person launch. If laser fire destroys it, both crew are lost and the rescue ends. The empty spare cannot replace them. If you already recovered the recorder, it remains in your hold and cannot be collected again.

Return to the Cevilis main orbital with the recorder. Open **W** to review the escort and **Enter** to authorise its route to Enmadan. The custodian assigns the original launch 1,000 CR for fuel. Its drive reaches 10 LY. The route uses the shorter of the launch and escort ranges. Its two crew travel aboard the launch, which has a 10 LY drive and a 13 LY tank. The two legs run through Verasel (G01-S069). The route respects your own fitted jump reach. Consent records the route and leaves both fuel accounts intact. [Original escort desk](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionRescueFlightBoard.swift)

Follow the marked launch to Verasel. Keep clear of its drive and give it room to enter the port. The custodian pays 2.2 CR for the 1.1 LY of fuel needed to reach Enmadan. The launch then departs through its own opening. Each jump uses the launch's fuel. Carry the recorder on your own ship and keep enough fuel for both legs.

Clear the arrival point at Enmadan so the launch can enter. Wait for it to berth, then dock your recorder carrier at the main orbital. Press **W** to review the two crew and their recorder. **Escape** leaves the recorder aboard. **Enter** hands it over and returns the remaining 997.8 CR to the Cevilis custodian. The crew and launch remain at Enmadan. [Original rescue receiving](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionRescueReceivingBoard.swift)

### Enron utility crew

After Enmadan receives the survivors, fly to Enron (G01-S190) and dock at its main orbital. Press **W** to review the maintenance work. **Enter** authorises work on the inlet valve, the buffer relay and the return valve. Each module has one sealed repair kit owned by the local crew. Authorisation leaves all three faults open and all three kits at the station. [Original Enron crew desk](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/NativeWayfarerInductionUtilityBoard.swift)

Launch and select **Front**. The three modules are 300 m apart. The inlet is at (60,000, 20,000, 0) metres in the station frame. The buffer and return lie along the positive X axis. The cockpit shows the nearest unfinished module. **R**, **U** and **F** give the distance in metres to the right, up and forward relative to your ship. Negative values mean left, down or behind.

1. Centre the module. Stop about 100 m from its face. Keep a clear line of sight, aim within 2° and hold speed at or below 1 m/s.
2. Press **Enter** to review, then **Enter** again to arm. Stay 50–150 m from the surface for 20 seconds of work. **Q** stops work. Changing view or losing contact also disarms the tool. Progress survives a save. Review and arm again after Continue.
3. Repeat for each remaining module. When the cockpit shows **3/3**, dock at Enron. Open Commander with **0**, then press **W** and **Enter** to confirm the three handovers.

### Choose and sign the charter

Fly through Navidor to Avenor. Open **W** in Commander. Each operator has six windows and keeps the first two for local use. There is no default choice.

| Key | Policy | Capacity available to share |
| --- | --- | --- |
| Left arrow | Pool unused windows | Windows 3–6 above each local minimum |
| Right arrow | Protect reservations | Only window 6, released when each operator signs |

**Esc** cancels the review. **Enter** commits the selected policy. Visit the Renas clinic, the Enmadan workshop and the Enlirin seed custodian in any order. At each main orbital use **W** and **Enter** to record that operator’s signature. Reach Enlirin through Navidor.

### Certify the network and close the case

Return to Avenor. Leave one tonne free and keep enough credits for one tonne of Food. Check that your ship has the range and fuel to reach Renas. Open **W** and confirm with **Enter** separately for each step.

1. Audit the current Food quote and a permitted route window. The audit buys nothing and uses no fuel.
2. Ask Tomas Veil to certify the four receiving chains, the utility work and the signed charter. Certification pays nothing.
3. Confirm final receiving with Evi Senn. This saves the accreditation, your charter, **7,600 CR** and one **exchange-unbooked-window** clue together. Press **Shift+J** to check the clue. Continue retains the award and cannot pay it again.
