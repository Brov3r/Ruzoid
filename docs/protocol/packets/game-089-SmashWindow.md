# SmashWindow

[Packet index](README.md#two-player-observations) · Game ID 89 · `86 00 59` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 16 | 1 | R | 10451 | 15434 |
| M | Server | 2 | 16 | 1 | R | 10454 | 15437 |
| N | Client | 1 | 16 | 1 | R | 558 | 558 |
| N | Server | 1 | 16 | 1 | R | 561 | 561 |

Reference: `PacketTypes.PacketType.SmashWindow` and `SmashWindowPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize an action on a window. A NetObject locates the window using a kind, object index and tile coordinates. A one-byte action follows. Receivers apply the change to that window. N558 and N561 also carry [broken glass](game-137-AddBrokenGlass.md).

## Observed action

M10451 → M10454, M15434 → M15437 and N558 → N561 preserve the complete
envelope in both directions. Each uses `NetObject` kind 1, nonnegative
i16 object index, i32 X, i32 Y and signed byte Z, then action byte 0
(`SmashWindowPacket.Action.smashWindow`). The associated glass occupies
an adjacent square in all three pairs.

**UNVERIFIED** — other actions on the wire, effects on collision and sound.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)

## Client behavior

The client sends the window action in `IsoWindow.smashWindow`. It also
changes its local sprite, removes glass attachments and invalidates paths
through this square. On receipt, `SmashWindowPacket.processClient` resolves
the current object and applies the remote action only to an `IsoWindow`.
The destroyed flag guards against a second smash. The remote action does
not send another 89. The separate [glass report](game-137-AddBrokenGlass.md#placement)
has no window ID. These messages can arrive in either order because their
reliable delivery is unordered.

`CellLoader` distinguishes a frame (`WindowN` or `WindowW`) from an
actual pane (`windowN` or `windowW`). Ordinary wall overlays attach to an
existing matching anchor. A qualifying floor, frame and intact pane thus
give the pane index 2, provided no other object was inserted before it.
The host tile is immediately east of a west pane's opposite square or
south of a north pane's opposite square. See `GridSquareEdgeElement`,
`IsoGridSquare.getOppositeSquare` and `IsoWindow.isInvincible`.

The sanitized sample checks the message layout. Its replacement
coordinates do not establish which edge contained a pane. Client-side
prediction makes visual rollback after rejection **UNVERIFIED**. No
separate denial packet has been observed.

## Ruzoid policy

The single-client context menu uses [122](game-122-NetTimedAction.md#building-window-request)
before any impact. A validated timed request reserves the pane and
opposite tile on the tick. Its completion changes the pane and places
glass only on clear ground, without waiting for extra client messages.
Standalone reports never duplicate a reservation.

The tick accepts a pair only from one admitted character standing on a
[known pane's tile](../../../tools/map-discovery.md#window-candidates)
at both reports and at submission. The index, level and opposite glass
landing must match. Either half can arrive first. The tick keeps one
incomplete pair per generation for one second. A sound, a report by
another player or an isolated glass report cannot trigger an edit.

After one [policy decision](../../EVENTS.md) a single SQLite insert
records both addresses under the active reset. Only a successful commit
changes the chunk indexes. The tick sends the same reliable envelopes to
nearby observers, including the actor. It replays changes on entry, on
entering a new chunk strip and on [216](game-216-ChunkObjectStateRequest.md#persisted-window-changes).
Failure or cancellation sends no success or fabricated correction.
The [solo check](../SOLO.md) verified the changed window menu and the
[immediate injury](game-167-PlayerDamage.md). These changes do not
replace a terrain file. Live delivery from the opposite tile, dynamic
barricades, alarms, pathfinding and stale caches remain **UNVERIFIED**.

## Pane over a bed

The [timed request](game-122-NetTimedAction.md#window-above-a-bed)
also identifies a west pane with a solid bed immediately opposite.
`IsoWindow.WeaponHit` smashes the pane before attempting to place glass.
The [bed prevents placement](game-137-AddBrokenGlass.md#bed-obstruction).
For a timed strike from the pane's own tile, the landing is the bed.
An unsolicited 89 or 137 cannot trigger it. Only the pane is broadcast
and replayed after commit. A strike from the bed instead sends glass to
the host when the host is clear. The ID 89
body is unchanged. The effect of that solo projection on a remote
observer remains **UNVERIFIED**.

## Timed strikes from either side

An authenticated [122](game-122-NetTimedAction.md#choosing-the-side-of-a-building-window)
can approach a known pane from either of the two adjacent squares.
The [glass destination](game-137-AddBrokenGlass.md#direction-and-occupancy)
depends on the actor. A blocked landing still permits 89. The signed
object index in 89 always refers to the pane on its original square.
Only direct reports keep the earlier paired-report restriction. The
new path does not trust a client-supplied landing.

## Operable panes

`IsoWindow.getThumpableFor` excludes an open or already destroyed
pane when no barricade is present. For an explicitly enabled
[window control](game-122-NetTimedAction.md#window-and-curtain-completion)
Ruzoid therefore accepts a strike only against a closed intact pane.
A reserved opening or curtain action on the same host prevents an
impact, and an impact reservation prevents either timed toggle.
The transaction includes the previous control revision, the damage,
the existing landing decision and any character injury. A failed
write preserves the previous control. On commit no intact ID 197
projection of that pane can be sent from a pending replay.

`IsoWindow.smashWindow` and `IsoGridSquare.removeGlassAttachments`
remove objects attached to glass and applicable light switches.
The supported edge curtains declare neither property. Their
independent object index and open state survive. A destroyed pane
is replayed through 89 with [137](game-137-AddBrokenGlass.md) only
when the landing allows glass. Live delivery after a simultaneous
strike and curtain action remains **UNVERIFIED**.

## Facade panes

The [road requests](game-122-NetTimedAction.md#commercial-glass-and-wall-mounted-objects)
identify permanent shop glass at index one and a separate pane after
a wall-mounted unit at index three. `CellLoader` creates an `IsoWindow`
for the combined wall and pane sprite. The permanent lock in `IsoWindow`
prevents opening it. Its independent smashed sprite offset and
`smashWindow` allow a strike. Both verified stack types require the
timed path. A raw 89/137 report cannot authorize them. The server only
applies a validated, committed strike. It retains the shopfront in a
separate reset-scoped table to preserve the index constraints of
existing window saves. The [glass landing](game-137-AddBrokenGlass.md#facade-panes)
and injury share its transaction. Actual 89 delivery for these targets
is **UNVERIFIED**.

## Multilevel windows

The existing [timed strike](game-122-NetTimedAction.md#multilevel-windows)
and the resulting 89 share the exact object index and signed floor.
`NetObject.write` sends the tile with signed byte Z. An approved
impact retires the intact pane at that full coordinate even when
another story contains a window directly above or below it. The
[landing](game-137-AddBrokenGlass.md#multilevel-windows) may suppress
the second message. The extra addresses only accept timed impacts,
never direct 89 or 137 claims. The additional save rows have independent
keys including Z and preserve legacy ground saves. Live nonzero-floor
impacts remain **UNVERIFIED**.

### Multiple panes on one square

The object ordinal disambiguates two panes meeting at a corner. An impact
on one must not retire the other. The loader maps a placed glass-removed
or shattered sprite back to its base before creating an already destroyed
`IsoWindow`. See `IsoWorld`'s reverse sprite lists, `CellLoader.DoTileObjectCreation`
and `ISSmashWindow.complete`. Neither state may create a second strike,
wound or glass placement. A map-authored destroyed sprite is already
visible to the client without replaying 89. Live corner cases remain
**UNVERIFIED**.
