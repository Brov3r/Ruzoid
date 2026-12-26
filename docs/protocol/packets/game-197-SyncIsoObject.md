# SyncIsoObject

[Packet index](README.md#two-player-observations) · Game ID 197 · `86 00 c5` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 30 | 28–31 | 2 | R | 1911 | 11490 |
| M | Server | 320 | 19–62 | 9 | R | 491 | 14646 |
| N | Client | 5 | 31 | 1 | R | 27368 | 38269 |
| N | Server | 87 | 19–62 | 7 | R | 4171 | 38276 |

Reference: `PacketTypes.PacketType.SyncIsoObject`. Observed sizes are samples, not protocol limits.

## Interpretation

Update a square object. Three i32 tile coordinates select a square. Byte fields select the object, presence and sync state before object-specific processing. The receiver resolves an existing object first.

**UNVERIFIED** — Class-dependent extensions and mismatch recovery.

## Build 42.23.0 reference layout

Both directions. Three i32 tile coordinates and four bytes for square object index, presence, state and class identify the update. GameServer.receiveSyncIsoObject checks the square, object and synchronization setting. The client updates the matching object.

Source: `PacketTypes.PacketType.SyncIsoObject` and `GameServer::receiveSyncIsoObject, GameClient::receiveSyncIsoObject`.

## Door report

V721 and eight more client frames have class 17 (`IsoObject` factory
`Door`), object index 2, presence 1 and state 0. For an ordinary door
`IsoDoor.syncIsoObjectSend` appends five boolean bytes (open, locked,
key-locked, attempted a locked toggle, attempted a barricaded toggle),
i32 health, i16 last player OnlineID and a boolean indicating further
garage door parts. V721 describes a closed and locked door, a failed
locked toggle, 500 health, player 0 and no garage parts.

The [reference codec](../../../crates/protocol/src/reference/simulation.rs)
checks this suffix, including the final parts flag. Ruzoid has
no authoritative door record at that address. The live server discards
failed attempts before dispatch, without trusting claimed health, changing
locks, broadcasting or issuing a success reply.

## Two reports for one door

The unmodified Build 42.23.0 client on Ruzoid sent two complete
client → server ID 197 envelopes in frame 375 of the solo transfer
session. Both addressed the same north-facing door in Muldraugh. Each
was a separate reliable, unordered message. Either can arrive first.
The client passed through the door in this run.

| Offset from marker | Type | Meaning and observed values |
| --- | --- | --- |
| 0 | u8, u16 | Game marker 134, packet ID 197. |
| 3 | i32 × 3 | Tile X, Y and floor Z, here (10768, 10267, 0). |
| 15 | i8 | Index in the square's object list, here 3. |
| 16 | bool, u8, u8 | Object present, sync state 0, class 17 (door). |
| 19 | bool | Open, false on the first report and true on the second. |
| 20 | bool × 2 | Locked, locked by key. Both false in both reports. |
| 22 | bool × 2 | Failed toggle against a lock or a barricade. Both false. |
| 24 | i32 | Reported door health in points, here 500. |
| 28 | i16 | Last player OnlineID, with −1 meaning no player. |
| 30 | bool | Garage parts follow when true. False ends this 31-byte form. |

The client map identifies the door sprite. Its initial lock state can
depend on sandbox settings and a random draw in the sprite constructor
of `IsoDoor`. In `ToggleDoorActual`, an eligible inside player can
clear a key lock. `setLockedByKey` can synchronize that change before
the obstruction check and the later open report. Frame 375 therefore
does not establish that the door was initially unlocked. Neither report
is a request to apply a single toggle.

In the reverse direction, `GameClient.receiveSyncIsoObject` looks up
the square, index and class. For matching doors `IsoDoor.syncIsoObject`
can replace lock and health values, change the sprite, trigger sounds
and temporarily disable collision for a known player. Blind forwarding
would grant these effects to an untrusted sender.

## Authoritative ordinary doors

`IsoDoor.syncIsoObjectSend` is the same writer in both directions.
After a remote update `IsoDoor.syncIsoObject` sends that layout to
other relevant connected players, excluding the source. A changed
ordinary door switches its sprite, plays an animation and invalidates
paths and lighting. The player ID can also drive sound and a temporary
collision exemption. The server must supply the actual actor.

The explicit control path in Ruzoid requires an unlocked [door state](game-215-ChunkObjectStateResponse.md#door-snapshots)
and a matching record in `door_controls`. The latter binds the same
reset, X, Y and object index to verified health 500, no barricade on
either side, no obstruction or custom lock, and a nonnegative local
revision. No row is generated from a client report. A saved snapshot
alone never enables interaction. The static [door filter](../../../tools/map-discovery.md#ordinary-doors)
also checks orientation and obstruction flags. As a conservative
substitute for the vehicle intersection test in `IsoDoor.isDoorObstructed`,
any vehicle in the inspected chunks prevents the interaction.

The admitted player must already have been sent this chunk's ID 215,
stand on the ground-floor host or directly across its edge, and match
the reported OnlineID. Lock flags and failed attempts must be clear.
Health and object identity must agree with the save. Only a change
from the current open state is a proposal. Same-state reports,
overlapping proposals on the chunk and repeated attempts during a
local 250 ms guard do not trigger another decision. This interval is
Ruzoid policy. ID 197 has no action number.

The tick asks policy once, checks authority again, then submits the
revision-checked change to the SQLite worker. A successful commit
refreshes the chunk snapshot and sends a newly encoded reliable
ID 197 to nearby observers. The actor has already applied the
transition locally. Pending snapshots use the new state. A full
observer mailbox or a departed actor uses paced ID 215 playback
instead. A veto or failed change never broadcasts a transition.

**UNVERIFIED** are the original door's initial state, live Ruzoid
observer delivery, ordering across delayed reliable messages and
changes involving keys, damage, scripts or barricades. The common
writer is tested against both client reports in frame 375. No server
ordinary-door capture was available for that interaction.

## Intact window and attached curtain

The Build 42.23.0 household reference run at tile (10720, 10630, 0)
links [ID 122 requests](game-122-NetTimedAction.md#window-and-curtain-completion)
to ordinary window and curtain state messages. XYZ and index occupy
the same offsets as for a door. The square at index 3 has an intact
west-facing pane and index 4 is its curtain. All messages are reliable
unordered and complete lengths include the three-byte envelope.

| Class | Observations | Bytes and fields |
| --- | --- | --- |
| Window 26 | Client frames 1126, 1191, 1226, 1413 | 28 bytes. Presence 1 at 16, state 0 at 17 and class 26 at 18. Five boolean bytes from 19 indicate open, destroyed, locked, permanently locked and glass removed. An i32 health in points at 24 is 50. Only open changes, in order 1, 0, 1, 0. |
| Curtain 8 | Server frame 1449 | 19 bytes. Presence 1 at 16 and open at 17, here false. Class 8 at 18 ends the message. |

`IsoWindow.syncIsoObjectSend` supplies the same writer for both peers.
`IsoObject.syncIsoObject` forwards a received change to other clients.
`IsoWindow.syncIsoObjectReceive` can replace all five flags, health and
the sprite. Arbitrary updates would overwrite locks and damage.
`IsoCurtain.syncIsoObjectSend` and `syncIsoObject` instead communicate the
open state in the common header and invalidate visibility and lighting.

Ruzoid accepts only a matching post-animation window report after the
same generation's approved timed request. The saved opening or the
[first indoor opening](#first-indoor-opening) determines the expected
transition. No failed attempt, damage, lock or curtain
report can create or modify a record. Nearby observers receive a fresh
window update after commit. A curtain change is sent to the actor as
well. Current states can be replayed on a visible ID 216 request.
These are separate messages because [ID 215](game-215-ChunkObjectStateResponse.md)
only carries a lock byte for a window.
After a [validated strike](game-089-SmashWindow.md#operable-panes) the
intact pane ceases to be eligible for ID 197, including a queued request.
A separate curtain projection remains valid.

**UNVERIFIED** are live Ruzoid delivery, stock replay timing, server
window broadcasts on a second client and curtain opening in this run.
The window writer is tested against both client positions. The curtain
writer is tested against the closed server update.

### First indoor opening

After an approved [indoor request](game-122-NetTimedAction.md#first-indoor-opening),
the only eligible new state is open, intact, unlocked, no permanent
lock, no removed glass and health 50. The timed owner must still stand
on the checked room side. The worker verifies the reset, character and
absence of a competing control, lock or impact in the same transaction.
A rejected or expired request cannot enable a later report. Reopening
and closing the committed pane use the normal revision check. The
client's report alone cannot create a window. On storage failure after
the first confirmed opening the server closes the actor's session for
a reload. It has no authoritative initial lock for a correction. A
saved pane still uses the stored projection. **UNVERIFIED** on a live
Ruzoid client after this change.

## Four garage sections

The solo Build 42.23.0 client sent two 80-byte class 17 envelopes
in the extra-actions run, samples 3 and 4. The first 31 bytes have
the [door layout](#two-reports-for-one-door) with the parts flag set.
Byte 31 gives a count of four. Each following 12-byte `NetObject`
contains u8 kind 1, i16 square object index, i32 X and Y in tiles
and signed i8 floor. The selected part occurs first and is included
in the count. The other parts follow in the previous then next
directions from that part. See `IsoDoor.syncIsoObjectSend`,
`getGarageDoorPrev`, `getGarageDoorNext` and `NetObject.write`.

| Report | Root Y | Part Y values in order |
| --- | ---: | --- |
| Open | 10262 | 10262, 10263, 10261, 10260 |
| Closed | 10263 | 10263, 10262, 10261, 10260 |

All parts have X 10769, floor zero and index 1. The client map has
four west-facing garage sections at these addresses. In increasing
Y order their `GarageDoor` values are 3, 2, 2, 1. The middle type
can repeat. The two ordinary 31-byte messages immediately before
this pair describe a different north door at (10769, 10277, 0), index 3.

For a matching received door `IsoDoor.syncIsoObject` can apply open and
key-lock values, update the part sprites and invalidate paths. The
offline reference codec checks only the captured four-part west layout
with matching indices. The [indexed group path](#indexed-garage-groups) validates garage
reports separately from ordinary doors.

## Oven settings

Extra-actions samples 5 and 6 are 27-byte client reports for class 16,
`IsoObject` factory `Stove`. At (10770, 10268, 0) the base map has an
oven at index 1, with a hood above it. The shared presence byte is 1.
State at offset 17 gives activation, false in both reports. After class
16 at offset 18, i32 at 19 is the timer in seconds (0 then 3,000).
The final f32 at 23 is the maximum temperature setting, 50.0 in both.
The temperature display unit is **UNVERIFIED**.

`IsoStove.syncIsoObjectSend` writes these fields. A remote
`IsoStove.syncIsoObject` installs the timer, temperature and activation,
queues container processing and updates generator state. Ruzoid checks
this shape offline only. Power supply, active cooking, ownership and
replication are **UNVERIFIED**. Neither report changes the live world.

## Multilevel windows

`IsoWindow.syncIsoObjectSend` and `IsoCurtain.syncIsoObjectSend`
encode signed i32 tile X, Y and floor Z, then the square-local object
ordinal. The class 26 and 8 payloads are unchanged. The world reader
checks the floor range −32 through 31 and the supported nonnegative
signed-byte ordinal before the pending action owner checks the full
address. The original ground-only API keeps its narrower contract.

A [timed request](game-122-NetTimedAction.md#multilevel-windows)
is mandatory. The exact prior row, or absence on the first indoor
opening, is tested at the same X, Y and Z. A committed projection
is coalesced per chunk and paced on the same budget as the ground
updates. It can be requested again through [ID 216](game-216-ChunkObjectStateRequest.md#multilevel-windows).
A snapshot of locks alone cannot restore the pane or curtain position.
Nonzero Z uses source-confirmed framing. Live basement and upper-story
delivery is **UNVERIFIED**.

## Map door activation

Build 42.23.0 `IsoDoor.canBeOpenFromInside` and `ToggleDoorActual`
permit a player inside either adjacent room to clear the original
lock before opening an ordinary door without `forceLocked`. The
first unlock report in solo frame 375 precedes the final open report.
Random initial locks and building key IDs cannot be inferred from
the sprite. Ruzoid keeps its existing explicit controls authoritative.
For a closed ordinary door only a verified room-side **opening** can
establish an unlocked state. A closed report alone, another floor,
an unverified swing, a locked flag or an attempt flag cannot establish
one. The independent index records a separate initial-open bit when the
map places the open member of a verified sprite pair. Such a leaf may
first close from either adjacent square. The same guard rejects an open
report that would merely repeat its placed state. The tick checks the exact indexed part, orientation, current
side, active actor and obstruction again before storage. The new
state is keyed by world reset, X, Y, signed floor and object index.

`IsoDoor.syncIsoObjectSend` writes the same i32 tile Z as the two
horizontal coordinates and a signed byte index. `IsoDoor.syncIsoObject`
applies a remote change with last player −1 without actor-specific
collision or sound effects. Ruzoid uses this form for replay of the
last accepted state on approach or [chunk request](game-216-ChunkObjectStateRequest.md).
If a change occurs after that leaf has already been sent during a
multi-tick replay and the actor can no longer be identified, the
latest anonymous state must still reach the viewer. Coalescing uses
one outstanding entry per changed door within the normal tick budget.
It does not synthesize a building key in [215](game-215-ChunkObjectStateResponse.md).
`IsoChunk.saveObjectState` starts at level zero. Its packed short and
end sentinel cannot represent general negative floors. No unsigned
reinterpretation of a basement address is performed.
Live replay to a second player, including the anonymous form and
upper-floor and basement doors, remains **UNVERIFIED**.

## Indexed garage groups

The [two observed reports](#four-garage-sections) use different sections
of the same door. `IsoDoor.syncIsoObjectSend` sends the selected section,
then all predecessors, then all successors. `NetObject.write` gives each
one its own signed short index. A west edge walks toward increasing Y
for predecessors, a north edge toward decreasing X. Both directions use
the same format. The count is read as a signed byte by `syncIsoObject`.
No group size, ordinal, floor or coordinate is inferred from the sample.

The session checks the exact length and shape before forwarding an
untrusted report. The tick compares every part in order with the full
[static group](../../../tools/map-discovery.md#multipart-door-panels).
No partial group, alternate root, omitted member or substituted ordinal
is accepted. A plain 31-byte report cannot operate a garage door.
`CellLoader.DoTileObjectCreation` locks a closed garage without a key.
`IsoDoor.ToggleDoorActual` permits initial opening from a matching indoor
room or the side designated by `InteriorSide`. The host is that side
when the marker is present. `toggleGarageDoorObject` clears the locks
on all members, including on closure. Reopening after a committed action
therefore permits either adjacent square. The actor must be on foot at
the selected edge on the correct floor. Closing checks all members for
vehicle interference using Ruzoid's conservative clearance policy.

One immutable decision and one revision apply to the entire chain.
The first end member identifies the chain regardless of the selected
part. The worker checks the reset, character, explicit controls and
revision before committing. Observers receive a newly encoded full group
with the verified actor. [Replay](game-216-ChunkObjectStateRequest.md#garage-groups)
uses a local root in each affected chunk and actor −1. A remote
`IsoDoor.syncIsoObject` updates the parts and their sprites together.
A veto, stale proposal or failed write cannot publish a success.

Live observer playback across chunk boundaries, incomplete groups,
custom locks, barricades, damage and live double-door relocation remain
**UNVERIFIED**.

## Additional single leaves and double doors

The ordinary 31-byte layout carries no separate material or double-door
tag. `IsoDoor` constructs a fence-family door with 100 health points
and an ordinary leaf with 500. A forced lock has its own rules and
does not qualify here. `IsoDoor.isDoorObstructed` checks solid and
solid-transparent objects, trees and vehicles on the host. A diamond
floor is not required for this check. `ToggleDoorActual` clears both
lock flags for a climbable leaf before the lock check. Other single
doors still require a room side or an already open or committed state.

`CellLoader.DoTileObjectCreation` clears the locks on double doors.
`IsoDoor.toggleDoubleDoor` issues a single update through the first
outer leaf when it exists. In `syncIsoObject` the receiver performs
the grouped change only when the requested opening differs. The
middle members move and are appended to their new squares. No garage
extension is present. The tick binds the first member to the original
four-member assembly and verifies the actor on the current footprint.
Only complete groups with verified clear sweeps and no displaced object
indices qualify. A committed transition is stored under the stationary
end. The client handles movement and animation. A duplicate cannot
invert the stored state, and replay uses the same stationary address.

The common suffix is covered by the captured ordinary report. No
double-door or 100-point gate transition has been captured on Ruzoid.
Live material-specific effects, incomplete pairs, moving obstructions
and replay before all involved chunks have loaded are **UNVERIFIED**.

## Wooden wall health

`IsoThumpable.setHealth` calls `IsoObject.sync` for a placed object.
For a surviving [wooden wall](game-129-AddItemToMap.md#timber-wall-and-frame)
the server uses reliable unordered delivery. The 44-byte projection
starts with the usual three i32 tile coordinates, signed byte index
0 through 127, presence 1, state 0 and class 18. The class shares
`IsoObject.syncIsoObjectSend` for f32 water reserve 0, boolean fluid
container false and i32 health. No durability, rope or appliance state
is installed. `IsoThumpable.syncIsoObjectSend` then writes four false
flags for open and lock modes, i32 key ID −1, i32 health again, i16
last toggle player −1 and two false failed-toggle flags. A wall has no
player door toggle. The client checks the class and index before
applying the health. This is separate from changing a lock via 196.
**UNVERIFIED** on live traffic for this class. The server must establish
the observer's object order before issuing the update.
