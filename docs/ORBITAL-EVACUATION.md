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
boarding to a later physical Renas berth and its paid jump. The credit
award and clue come from the same receiving event. The
[carrier-loss receipt](ORIGINAL-PASSENGER-LOSS.md) binds the active boarding
to the terminal ship and the historical and current fit.
