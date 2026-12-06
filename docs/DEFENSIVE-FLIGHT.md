# Defensive flight practice at Avenor

At **Avenor main orbital (G01-S007)**, press **Shift+6** to review the optional lesson. Press **Enter** to consent or **B** to go back. You can use the starting ship. You need no targeting equipment, gunnery qualification, cargo or payment. A retired gunnery range leaves the course available even if its debrief is still open. The normal shared board limits still apply. Resolve your own live projectiles before you accept.

Launch with **L**. Fly clear of the orbital until the three inert beacons appear. The course uses your orientation at the moment it opens. **Shift+8** shows your position in metres relative to its centre beacon, speed in metres per second, current objective and hold time. If traffic occupies the course, give it room to pass. Its arrival resets an unfinished hold.

## Fly the course

Use the front view and manual flight controls. The gate positions below are relative to the centre beacon. The first gate is to its right as seen from the acquisition position.

| Phase | Where to fly | What to hold |
| --- | --- | --- |
| Acquire | Keep X and Y within 50 m of zero, Z between −500 and −350 m, and range between 350 and 500 m. | Face the centre within 5° with a clear line of sight for 2 seconds at 5 m/s or less. |
| Gate A | Enter the 40 m sphere at (+180, 0, −450) from outside. | Travel right at least 3 m/s laterally for 0.5 seconds. Keep total speed at 5–30 m/s and the nose within 30° of velocity. |
| Gate B | Reverse, cross X = 0 from positive to nonpositive, then enter the 40 m sphere at (−180, 0, −450). | Travel left at least 3 m/s laterally for 0.5 seconds, with the same speed and heading limits. |
| Withdraw | Keep X within ±250 m, Y within ±150 m and Z between −1450 and −1100 m. Clear the course radius by your hull radius plus 128 m. | Face at least 150° away from the centre for 3 seconds. Travel at 5–30 m/s and increase your range by at least 5 m/s. |

Keep your whole ship more than 32 m clear of every beacon throughout each step. An unsafe pass, actual discharge, ordinary harm or collision ends the attempt. The usual energy, ammunition, damage and legal effects apply. Pause and offline time give no progress. Continue restores the recorded measurements. Each new interval requires two live flight observations.

## Receive the trace

After withdrawal, the beacons retire. Fly back through Avenor's doorway. Use the hull that flew the lesson. Press **Shift+6**, review the debrief, then press **Enter**. If you exchange hulls first, **Shift+7** still lets you close the attempt without a trace. The first completion adds the **Defensive Flight Family Trace** to the **Shift+J** clue journal. The settlement is zero credits. **Shift+7** opens a separate review to close an active attempt at Avenor. A new attempt requires fresh consent.

The original source is `l337.training/defensive-flight` at `a11fe16924d87d06021816f9037952afcbac08db`. The [source inventory](DEFENSIVE-FLIGHT-SOURCES.json) records the original contract, implementation and tests. The Meridian World and desktop callback tests exercise normal controls, cold saves and reception.

## Continue from an earlier development build

The first T03 development build recorded the simulation tick at debrief. A hull exchange and a debrief could occur at the same tick. That format did not record which came first. Continue keeps the commander, property, other mission records and all four measured phases. A debrief that clearly preceded the exchange keeps its trace. If the owned carrier at reception cannot be verified, the journal withholds that attempt's trace. **Shift+8** explains the result. **Shift+6** opens a fresh review under the usual board and hull rules. Current saves record the account revision at receipt and can distinguish both orders at the same tick.

## Native Mac acceptance

G1 flew the signed build from `b48c571f5ae22918a5293478f6af3ca4872a800d` on Apple M5 Pro Metal. The first fresh commander overshot the centre and failed the near-pass check. With a second fresh commander, the player let the trader clear, acquired the centre, flew both gates and completed withdrawal at tick 20004. At that point the journal was empty.

The player engaged the stock docking computer after withdrawal. The ship entered Avenor through the doorway at tick 25125. The separate debrief added one trace. A new process continued at Avenor with one trace and the same 720.0 CR balance. G1's receipt is `NATIVE-T03-ACCEPTANCE.md`, SHA-256 `e36fdc7886ec75c2e07734d72f646e26ec72ddc7bc03226e0cc4b3eab4471bc1`.

G1 repeated the two hull-exchange orders and the retired T02 case on signed successor `5d353a9ae753c0608cb515c7cc2c0188fc21b344` using three isolated profiles. Before debrief, the replacement hull was refused live and cold, and closure paid nothing. After debrief, the original trace survived exchange and Continue. A separate commander launched T03 with the retired T02 record still open. The scoped native receipt is `NATIVE-T03-SUCCESSOR.md`, SHA-256 `10583a966e6554ea058938d03ae979a7fe6029079ef03c8f1d7772aa6df38283`.
