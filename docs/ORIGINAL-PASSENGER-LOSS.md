# Original passenger loss

G04, G05 and G14 use a shared World receipt when their occupied carrier is
destroyed. Each family supplies its own active boarding and cabin reservations.
G14 supplies the four original Avenor residents in boarding order.

The receipt binds the original owner, boarding berth and revision, physical
carrier, passenger identities, distinct fitted awake cabins and terminal
world and flight ticks. The carrier must be destroyed outside a dock. The
shared check uses its retained navigation and fitting history. The family
ledger supplies the active boarding and original roster.

The save reconstructs this receipt from the boarding record and the same
validated terminal combat state used by Continue. This adds no save field or
separate command. Failed publication leaves the previous profile intact.
Loading a terminal save constructs a historical view without replaying a
transfer, charging the passengers or issuing a clue. A previous living
checkpoint still carries its own reservations.

## Escape

L337's Mac **Launch Escape Pod** action uses Command+Shift+E and dispatches
`escape-pod`. It requires a fitted pod in flight and refuses while any
fitted berth is occupied. The refusal comes before the equipment spend or
custody transfer. The successful path for eligible carriers stages the
equipment spend, abandoned custody and craft replacement together.

Meridian currently has no physical player pod launch, craft replacement
after escape or independent cabin casualty producer. The Newt inspection
model supplies artwork and geometry. It supplies no escape authority.
An escape action with occupied private cabins remains unavailable.

## Source

The original files are from L337 revision
`a11fe16924d87d06021816f9037952afcbac08db`.

| Original file and lines | Evidence |
| --- | --- |
| `Sources/L337Mac/L337App.swift` 1157–1163 | Cockpit action and binding |
| `Sources/L337Core/Game.swift` 5635, 6499–6601 | Dispatch, occupied-berth refusal and staged escape |
| `Sources/L337Core/Game.swift` 7929–7943 | Native save stages the loss check |
| `Sources/L337Core/NativePeopleStation.swift` 239–281, 463–473 | Bound original members and publication of loss or eligible escape |
| `Sources/L337Core/NativeOriginalEvacuationBoard.swift` 402–451 | G14 applies a genuine care, loss or escape transfer to its own batch |
