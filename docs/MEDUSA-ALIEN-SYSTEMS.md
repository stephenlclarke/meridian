# Maximum SH171 Medusa systems

At a station, press **Ctrl+Shift+X** and keep **Activate / refit Medusa at maximum**
selected. Press **Enter** to review, then **Enter** to confirm. From the Equipment
screen, choose a slot and use the displayed **Fit**, **Store** or **Buy** action.
Enter reviews the action for the selected item.

| System | Maximum test fit |
| --- | --- |
| Alien Warp Drive | Jumps on the first physics tick. It bypasses local mass lock, while route and fuel rules still apply. |
| Alien impulse | Speed 80, acceleration 24, and pitch, yaw and roll rates of 2.1, 2.0 and 2.4 in the game's flight units. |
| Alien shields | 5,520 units per bank and twice the Elite recharge rate. |
| Singularity cargo hold | 60,000 tonnes. The stock hull can take 22 tonnes after the hold is stored. |
| Alien Lasers | Four separate mounts. Each laser deals 128 damage and takes four physics ticks to cool down. |
| Alien Targeting Computer | Selects up to four visible hunting pirates within 30° of the current mount. One trigger uses one energy and heat charge for the volley. |

The targeting computer requires a clear physical ray to each ship. It excludes
pirates with critically low hull energy or EMP-disabled systems. Ordinary
traffic currently admits one hunting pirate per local system. The limit of four
applies when the active scene contains multiple eligible ships. Without an
eligible lock, the Alien Laser fires straight along the selected mount.

Bulk trades with the fitted Singularity Store use one receipt per order.
Station stock, cash and cargo reservations still apply. Continue keeps the
full order and its cargo.

This preview introduces directed-fire receipts. Continue checks the targets
against their retained combat resources at the time of each shot. Earlier
published previews recorded ordinary single-ray laser fire.

Store Fuel Scoops or E.C.M. in Equipment and use the matching XYZZY action to
fit the same item again. Continue retains the fit.

The maximum fit reuses the SH171 geometry and the original modular ownership
ledger. The published legacy fit, the isolated geometry preview, the paid stock
hull and the campaign encounter keep their own fit rules. The [original drive
policy](https://github.com/stephenlclarke/l337/blob/0d8cc9ebe0018bf74b0d9fa10ef23b70339dd6b0/Tests/L337CoreTests/HyperspaceDrivePolicyTests.swift)
records the instantaneous alien jump and zero mass-lock multiplier. Adjust the
finite maximum outfit values in
[`medusa_tuning.rs`](../crates/meridian-core/src/medusa_tuning.rs).
