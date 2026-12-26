# AddBrokenGlass

[Packet index](README.md#two-player-observations) · Game ID 137 · `86 00 89` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 12 | 1 | R | 10451 | 15434 |
| M | Server | 2 | 12 | 1 | R | 10454 | 15437 |
| N | Client | 1 | 12 | 1 | R | 558 | 558 |
| N | Server | 1 | 12 | 1 | R | 561 | 561 |

Reference: `PacketTypes.PacketType.AddBrokenGlass` and `AddBrokenGlassPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Add broken glass after a window event. Two i32 tile coordinates and one signed floor byte locate the glass. The server relays the change and observers apply it to the square. N558 and N561 also contain [89](game-089-SmashWindow.md).

M10451 → M10454, M15434 → M15437 and N558 → N561 preserve the glass
envelope exactly. In every case the glass coordinates identify an
adjacent square on the same floor as the [window](game-089-SmashWindow.md).
The two events have independent positions.

**UNVERIFIED** — placement on unavailable squares and associated injury behavior.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)

## Placement

On the [timed building path](game-122-NetTimedAction.md#building-window-request)
the server selects the landing from the registered orientation and emits
glass on clear ground after the pane transaction commits. It never accepts a landing
address supplied in the action arguments. The [solo check](../SOLO.md)
recorded the landing one tile west. The exterior perspective verified
the broken pane, leaving the indoor floor object **UNVERIFIED** visually.

In Build 42.23.0 `IsoWindow.addBrokenGlass` chooses the side away from
the actor. A player on the pane's tile therefore sends the opposite
square. From the other side the client can choose the pane's own tile.
The latter case remains **UNVERIFIED** on the wire. See
[pane orientation](game-089-SmashWindow.md#client-behavior).

`AddBrokenGlassPacket.processClient` resolves the reported square and
calls `IsoGridSquare.addBrokenGlass` if loaded. `isFree(false)` ignores
characters but checks for a solid floor, solid obstacles and trees, with a
special case for stairs. No second object is added when broken glass
already exists. A newly created instance can itself trigger a client
report. A standalone report does not establish that a window was smashed.

## Bed obstruction

At the [recorded west pane](game-122-NetTimedAction.md#window-above-a-bed)
a player on the host square would send glass west onto (10757, 10267, 0).
The bed on that tile contributes `solidtrans` to the square. Under
`IsoGridSquare.isFree(false)` this blocks glass placement, with no stairs
exception here. `IsoGridSquare.addBrokenGlass` returns before creating
or transmitting any new object. Ruzoid stores and replays only the
[pane](game-089-SmashWindow.md#pane-over-a-bed) in that case. No 137
goes to the actor's side as a substitute.

## Direction and occupancy

In `IsoWindow.WeaponHit` the destruction precedes the call to
`IsoWindow.addBrokenGlass`. A north pane uses the actor's Y relative
to the host's Y and a west pane uses X. From the host the destination
is the north or west neighbor respectively. From that neighbor it is
the host itself. This distinction is separate from the [object index](game-089-SmashWindow.md#timed-strikes-from-either-side).

`IsoGridSquare.addBrokenGlass` requires a free floor and no existing
glass. A solid or solid-transparent object or a tree can prevent the
new glass object. The stair exception in `isFree(false)` requires
separate handling. Loose inventory and other characters do not by
themselves establish a blocked landing. Ruzoid uses verified static
tiles and tracks glass separately from the destroyed panes. Two impacts
on the same landing produce only one 137 entry. Dynamic obstacle changes
and the visual result on the reverse side remain **UNVERIFIED**.

## Facade panes

For [additional timed impacts](game-089-SmashWindow.md#facade-panes)
the verified surface pair must have two clear, non-overlapping ends.
`IsoWindow.addBrokenGlass` chooses the other side of the pane given
the actor position. At the observed shopfront, a western approach
therefore places glass on (11687, 8375, 0). At the separate pane with
a wall-mounted unit it places glass on (11685, 8389, 0). The requests
do not record the actor side. The example uses a western approach.
Live projection at these sites is **UNVERIFIED**.

## Multilevel windows

`AddBrokenGlassPacket` writes i32 X and Y and signed byte Z.
`IsoWindow.addBrokenGlass` chooses the pane side opposite the actor
at the same elevation. It does nothing if the target square is absent.
`IsoGridSquare.addBrokenGlass` requires `isFree(false)`, including a
solid floor and no solid, solid-transparent or tree obstruction on the
ordinary non-stair subset. An exterior void on an upper story therefore
receives no glass. No search for a lower floor occurs.

A [timed impact](game-089-SmashWindow.md#multilevel-windows) commits
the checked result once. Coalescing and [glass contact](game-175-PlayerSteppedOnGlass.md#multilevel-windows)
use all three coordinates. In `IsoGridSquare.isFree(false)` the six
north or west stair segments override the floor and obstruction check.
In contrast `canStand` permits a solid-transparent square next to a
window. This authorizes a position but cannot itself authorize glass.
Both predicates are evaluated separately for each side. Ambiguous
surfaces have no authority. Live nonzero-floor delivery is **UNVERIFIED**.

### Movable furniture

The checked one-tile furniture sites across a pane always have a plain
floor. `IsoGridSquare.canStand` permits both a bare floor and a transparent
solid adjacent to the window. All fifteen movable storage variants retain
this permission. Only eleven have `solidtrans`. They suppress loose glass
while present. The remaining four small chests have neither `solid` nor
`solidtrans`. A successful `IsoGridSquare.addBrokenGlass` appends an object,
so a subsequent furniture placement cannot assume the former bare-floor
ordinal. Removal of existing furniture is still possible.

The tick excludes a pending move and reserves a variable landing until
the impact resolves. The worker verifies the furniture identity and
revision and commits the snapshot with the impact. A later pickup does
not create glass retroactively. Competing changes and an invalid snapshot
must never produce a successful 89 or 137. Live verification of a strike
across a relocated container is **UNVERIFIED**.
