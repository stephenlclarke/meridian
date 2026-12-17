# External isolation work

At the Avenor main station, open Commander details and press **Shift+V** to review Lerr’s offer. **B** returns to the previous screen. **Enter** accepts the job and puts the original Lerr Isolation Programmer in your hold. It occupies one tonne. The round trip costs 34 fuel tenths each way at the stock rate. Lerr checks current outward fuel and the capacity for the return leg.

Fly to Renas. Use **Tab** to select the primary or reserve feeder. Each is a stationary six-metre enclosure. Aim at its outward face from 50–150 metres. Keep the feeder centre within two degrees of the front sight and relative speed at or below one metre per second. Allow room for your hull when flying between the two.

Press **Enter** to review the selected feeder and **Enter** again to arm the programmer. The meter shows source energy, delivered load, work time and verification time. Each connected feeder transfers one unit per second while the pair is present. After 20 seconds of measured work the contact opens. Keep the same feeder in view for a further second to verify zero flow. Repeat for the other feeder. A dry circuit still requires the physical opening and later verification.

**Q**, a target change, pause or leaving the front view interrupts the tool. Cold Continue preserves the attained work and both energy accounts. Select, review and arm the original feeder again to continue.

Fly back to Avenor and enter the port. In Commander details press **Shift+V**, then **Enter**, to return the same programmer. Two verified feeders pay 970 CR and record the isolation-work clue once. **Shift+Y** reviews ending the job unpaid. Away from Avenor the programmer stays on board until its actual return to Lerr.

## Earned checkpoints

The continuous Rust regression drives a fresh stock commander and compares the save bytes at each checkpoint. Use a copy in an isolated profile.

Ubuntu x86-64 uses the saves from the same test journey on Ubuntu 26.04.1
with Rust 1.99.0. The [capture run](https://github.com/stephenlclarke/meridian/actions/runs/50087341049)
verified all checkpoints by decoding and encoding them again.

| Save | Position in the journey |
| --- | --- |
| `avenor-before-loan.meridian` | At Avenor before borrowing the programmer |
| `renas-primary-approach.meridian` | At work range of the primary feeder with both contacts connected |
| `renas-reserve-approach.meridian` | At the reserve feeder after opening and verifying the primary |
| `avenor-before-return.meridian` | Docked at Avenor with both receipts and the original tool aboard |

The original family is `l337.contract/isolation-work`. Its provider owns the pair. The parent owns the loan, payment and `isolation-work-family-trace`. The historical Swift run recorded 22 issues in 41 selected tests. [Original source pins](SOURCE.json)
