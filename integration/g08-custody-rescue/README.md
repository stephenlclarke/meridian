# Consented custody rescue

At the Cedamar main orbital, open Outfitting and select **G08 Consented custody rescue**. DAIN offers one incident. Fit a targeting computer, salvage targeting, Fuel Scoops and two separate working awake cabins. Keep one cargo tonne free. The ship needs the fuel and drive range for the 1.975 LY jump to Celalen. Acceptance reserves the cabins and the tonne.

Launch and select the salvage target filter. Select Neri Voss’s capsule or Ilan Rook’s capsule. Centre the original body at the lower intake, 45 m below and 55 m forward of the ship. Approach at 15 m/s or less and steady the controls. The whole capsule must fit through the opening. The two capsules lie 5 km to either side of the station axis and 20 km forward.

Return the recovered person to Cedamar and select **Receive capsule**. Recover the other capsule and return that person to care. Select **Request both survivors’ transport replies**, inspect their answers and then select **Board both consenting survivors**. The original emergency record lies 4 km above the station axis and 24 km forward. Recover it with the same fitted intake.

Fly directly to Celalen, enter its main orbital and select **Receive both people and their record**. Reception pays 1,020 CR and adds the custody-rescue clue to the Unwritten Route journal. Both persist after Continue. At Cedamar, **Return safely and close** ends the contract without payment.

The cockpit and target display show the detailed SH040 artwork at its original calibration of 60/19 metres per unit. Laser hits use the calibrated native shell. The intake checks clearance for that whole shell.

The frozen definition names both people and fixes the source, receiver, three stationary SH040 actors and final payment. [Original source pins](SOURCE.json)

## Earned checkpoints

The continuous Rust test starts a stock commander, pays for the fittings, visits each port and compares six saves to the committed bytes. Open a copy in an isolated profile.

Ubuntu x86-64 uses the saves from the same test journey on Ubuntu 26.04.1
with Rust 1.99.0. The [capture run](https://github.com/stephenlclarke/meridian/actions/runs/50087341049)
verified all checkpoints by decoding and encoding them again.

| Save | Next action |
| --- | --- |
| `cedamar-before-accept.meridian` | Review DAIN’s incident at the source station. |
| `neri-approach.meridian` | Fly straight at 13.5 m/s to collect Neri, then return to Cedamar care. |
| `ilan-approach.meridian` | Collect Ilan and return the second person to Cedamar care. |
| `cedamar-before-boarding.meridian` | Request fresh replies after Continue, then board both people. |
| `record-approach.meridian` | Collect the emergency record with both original people aboard. |
| `celalen-before-reception.meridian` | Review reception, confirm it once and check the cold receipt. |
