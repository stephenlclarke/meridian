# Registered orbital evacuation

Avenor's residential wing needs a life-support overhaul. Sera Venn, Tavi Noll,
Eren Pell and Mara Quill seek passage to Renas main orbital. The office has
one group per commander. The trip has no deadline, deposit or mission cargo.

1. At Avenor, fit four empty private cabins with working life support.
   Each cabin uses 5 t of hold and one equipment unit. Four Economy Cabins
   cost 10,000 CR. Packed Stasis Cabins cannot carry these residents awake.
   Other passenger services can already occupy a fitted cabin.
2. Open **Equipment → G14 Registered orbital evacuation → Request replies**.
   Review and confirm the request. Check the four individual replies.
   A refit, a new berth or Continue can expire the offer. Request fresh
   replies if it expires.
3. Select **Board all four** and confirm. Each resident reserves a distinct
   fitted cabin. Boarding uses one of the three active Original service slots.
4. Launch and jump to Renas. The direct route is 3.365 LY and uses 34 fuel
   tenths with the stock drive. Fly into the main orbital station. Select
   **Renas care / receive all four** and confirm to earn 1,065 CR and the first
   trusted orbital evacuation clue. The receiving station releases all four
   cabins.

At Avenor, the office can withdraw all four requests before boarding. After
boarding, Avenor care can receive all four without payment. The office reserves
room for withdrawal even after repeated refused offers. Either action
closes the finite group. If the occupied ship is destroyed, Continue retains
the original boarding and the shared carrier-loss receipt. The commander
earns no fee or clue from a loss.

## Source and save evidence

The source manifest identifies the original batch as
`avenor-orbital-evacuation-01` and the mission as
`l337.contract/orbital-evacuation`. The [source inventory](ORBITAL-EVACUATION-SOURCES.json)
records the original bytes from L337 revision
`a11fe16924d87d06021816f9037952afcbac08db`.

The equipment ledger replays the named offers against the route, fuel and
individual cabin IDs at each action. The final withdrawal and all four
replies share the same Avenor office event. Paid care binds the original
boarding to a later physical Renas berth after an occupied Avenor–Renas jump paid from the tank. The crew can stay aboard for a later visit. Each accepted offer keeps its assigned cabin if another service frees earlier rooms. Fatal loss lists people in stable person-key order and keeps each person's cabin assignment. The credit
award and clue come from the same receiving event. The
[carrier-loss receipt](ORIGINAL-PASSENGER-LOSS.md) binds the active boarding
to the terminal ship and the historical and current fit.

## Native Mac acceptance

G1 flew the paid journey on Apple M5 Pro Metal at signed revision
`0cd28f63771e1c79bce4cd7a63d76175ede8e374`. The earned Avenor checkpoint
opened with 13,469.9 CR and no cabins. Four Economy Cabin purchases cost
10,000 CR. The four residents boarded in distinct cabin IDs 114542–114545.

The stock drive used 34 fuel tenths. The docking computer entered Renas at
visit 31, sequence 16. Backing out of the care review preserved the save
bytes. Confirming it raised the balance to 4,534.9 CR. A fresh process
restored all 96 remaining fuel tenths, that balance and one family trace.
A second visit to the receiver left the balance unchanged.

G1's `NATIVE-G14-ACCEPTANCE.md` receipt has SHA-256
`57033bd5d92fea29ea640d364483613894ac6fb1eb47ca3ae4c9fa7c400104e2`.
The automated core tests cover withdrawal, shared reservations and fatal loss.
