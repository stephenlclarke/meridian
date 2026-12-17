# Glass Meridian charter desk

At a main orbital station, open the Clue Journal with **Shift+J** and press **I**.
From the normal docked mission controls or the station Market, press **Shift+I**.
Review the survey mandate. Press **Escape** to leave the review, or **Enter** to
open the case and save it. You can request the inquiry from a fresh commander.
The desk requires no credits, cargo space, paid campaign or completed job.

The first request binds the mandate to the current commander, ship and station
visit. The charter assigns its intake and independent review duties to two
distinct subjects. Its three challenges refer to the traffic notice, the
certified clock and the independent reference. Open the desk again after
Continue to see the case and its issuing station.

On departure from the issuing station, the flight computer screens the orbital
approach, nearby ships and moving objects. It reserves the first clear survey
site. Open **Shift+J** and press **I** to read the range. The site keeps its
orbital position when you move or Continue. The long support carries three
receiver heads. Their exposed front faces are amber. Your ship stops before
the hull crosses a receiver or the support. Point the ship’s nose at an amber
face from 250 to 1,500 metres. Open the inquiry journal to read the receiver
number and surface range while it is in sight.

Measure receivers 1, 2 and 3 in order. Keep the front sight on the exposed
face for 12 uninterrupted seconds of flight. Braking to a stop can help keep
the sight steady. The journal shows the time in sight and the period between
observed reference pulses. A completed measurement increases the recorded
count. After Continue, you keep completed measurements and start any unfinished
measurement again.

After all three observations, sight a receiver and open the inquiry journal.
Use **Left** or **Right** to turn its repeater by one detent. Each detent adds
45 degrees of phase lag. The control wraps after eight positions. The applied
setting changes on the next reference pulse.

The archive requires offsets of 0, 45 and 90 degrees on receivers 1, 2 and 3.
After setting them, return the front sight to receiver 1. Open the inquiry
journal and press **T** to arm a trial, then close the journal. Keep each
receiver in sight until four reference pulses delimit three complete cycles.
The trial checks each output against its own archive offset. If the sight or
configuration changes during a measurement, arm a fresh trial. Once a channel
passes, turn to the next receiver. Continue retains a certified trial and ends
an unfinished one. Return to the issuing main station and dock. Open the charter desk and press
**Enter** to submit the measurements and the certified trial to the independent
officer. The officer checks the three archive origins and records the original
case status. The audit is saved at this point. Press **Enter** again to close
the inquiry. The Clue Journal then includes **The missing instant** for this
source. The inquiry awards this clue once. It carries no mass or credit award.

This route uses a living main station. Recovery at a surviving station or a
receiving tender after destruction of the host remains outstanding.

## Convoy Watch

At a main orbital station open **Shift+J**, then **V**, or use **Shift+V** while docked. Confirm the Convoy Watch mandate with **Enter**. Use **V** in the journal during flight to read its receivers and operate the repeaters. The case uses the convoy registration editor, convoy protection custodian and watch reference curator archive records, in that order. Measure and calibrate all three receivers, complete the trial, then return to your issuing station for audit and closure. Closing adds one Convoy Watch clue to the journal. The inquiry is free and has no cargo or payment. You can resume either inquiry at a main station. Continue retains both case records.

The [bundled source record](../integration/w06-charter-inquiry/REGISTERED-MODEL.json) identifies the three original model payloads, their source fragments and the shared calibration. The [approved registry](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/Resources/MissionPacks/native-unwritten-route/charter-archive-registry.json) defines this free archive path.

## Source

The original free inquiry is specified in the
[recovery policy](https://github.com/stephenlclarke/l337/blob/c70110b292077588a0855fb48127adfb1b611c9d/docs/meridian/missions/gameplay/recovery-policy.json).
The bundled institutional service, duty assignments and archive correspondence
come from the [approved C01 source](https://github.com/stephenlclarke/l337/blob/19a177e66093716928947f7246e0b664e4a6ad07/Sources/L337Core/NativeC01CharterArchiveApproval.swift).
The original archive and calibration bytes and MIT notice are retained in
[the source directory](../integration/c01-charter-inquiry).
