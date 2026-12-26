# PlayerUpdateReliable

[Packet index](README.md) · Game ID 13 · `86 00 0d` · **Both directions**

Report the primary player's current position after
[ConnectedPlayer](game-007-ConnectedPlayer.md). This is a client claim.
The session owner must check movement against the current world and
the identity admitted on this connection before accepting it.

## Evidence

The two no-Steam joins contain 76 client records with flags `60` hex
(reliable ordered, channel 5). Each run contains 16 distinct positions.
The lengths below include the three-byte game envelope.

| Prediction | Animation variables | Bytes | A count | B count | Example |
| --- | --- | ---: | ---: | ---: | --- |
| 0 | IdleSpeed | 42 | 47 | 7 | A710 |
| 0 | WalkInjury, WalkSpeed | 47 | 8 | 10 | A1640 |
| 1 | WalkInjury, WalkSpeed | 47 | 0 | 4 | B789 |

`ConnectionPlayer` writes a local slot in this direction.
`PlayerPacket`, `Prediction` and `PlayerVariables` establish
the order below. `NetworkPlayerAI` supplies the current X and Y and
the integer floor in both prediction modes seen in A and B. Direction,
speed and distance let a receiver predict subsequent motion. In B789
the distance byte is 20 (2.5 tiles) and B812 has 17 (2.125 tiles).
Saving a projected point would move the survivor beyond the reported
location. Type 0 also occurs during movement. Neither its presence nor
the animation variables reliably establish that the survivor stopped.

The first two-player no-Steam capture on 2026-12-22 adds three combinations.
Frames in this table and the pathfinding section refer to that recording
of the unmodified clients and reference server.

| Frame | Prediction | Variables | Speed in tiles/s | Distance byte |
| ---: | ---: | --- | ---: | ---: |
| 1546 | 1 | IdleSpeed | 0 | 0 |
| 1552 | 1 | IdleSpeed | 1.417 | 13 |
| 1917 | 1 | WalkInjury, WalkSpeed | 0.1034 | 0 |

The animation list depends on the action state in `PlayerVariables.set`.
It need not change on the same frame as the movement prediction.
`NetworkPlayerAI.setMoving` scales the movement speed by 1.2 seconds
and quantizes that distance to whole eighths of a tile. A short enough
prediction therefore encodes zero. `Prediction.parse` only divides by
speed when the encoded distance is positive.

## Layout for predictions 0 and 1

All offsets start at the game envelope. Multibyte values use big-endian order.

| Offset | Type | Field |
| ---: | --- | --- |
| 0 | 3 bytes | `86 00 0d` |
| 3 | i16 | Connection-local player slot from the client (zero in both joins), OnlineID from the server |
| 5 | u8 | Prediction type, 0 or 1 |
| 6 | 3 × f32 | Current X and Y in tiles, then floor Z |
| 18 | 2 × f32 | Facing and movement directions in radians |
| 26 | f32 | Movement speed |
| 30 | i8 | Prediction distance in eighths of a tile, zero for type 0 |
| 31 | u16 | Player state flags, including running (bit 3) and sprinting (bit 4) |
| 33 | u8 | Animation variable count N |
| 34 | N × 5 bytes | Each variable is a one-byte ID and an f32. IDs are 0 for idle or 1 then 2 for movement. |
| 34 + 5N | flag | Disconnected, false |
| 35 + 5N | i16 | Hit vehicle ID, −1 for no collision |

Ruzoid accepts X and Y in `[0, 65536)` and whole floors from −32 to 31,
matching the current world bounds. It checks finite readings, directions
within ±π, nonnegative speed, the complete variable layout and the
three-byte trailer. A type 1 prediction with positive distance needs
positive speed. A type 1 distance of zero is accepted when
`speed × 1.2 × 8` is less than one.
The speed field can remain nonzero in type 0. No movement is extrapolated.

After confirming local player delivery, Ruzoid accepts reports only for
the session's own primary character. The [world loop](../../SERVER.md#position-checkpoints)
checks travel against its active time, coalesces changes and queues the
last validated position on exit. Unsupported reports leave the previous
position intact. There is no direct game reply to an accepted report.
The [stock client check](game-007-ConnectedPlayer.md#stock-client-verification)
confirmed that walking outside changed the position loaded on the next join.

## Pathfinding

The same two-player capture contains 55-byte reports with prediction 2
in frames 11617, 11624 and 11631. The three current coordinates retain
their offsets. Two additional big-endian f32 values at offsets 31 and
35 identify the next path point's X and Y. The flags, variable count,
WalkInjury and WalkSpeed variables and trailer all shift by eight bytes.
The distance byte remains zero. `NetworkPlayerAI.setPathFind` and
`Prediction.parse` distinguish the waypoint from the current position.
Ruzoid checks both waypoint coordinates against the same horizontal world
bounds. Only the current position goes to the character store.

N34811 → N34813 and N34830 → N34832 contain 50-byte reports with
prediction 2 and a single IdleSpeed variable. Both client reports have
positive speed and zero distance. The waypoint differs from the current
position on both axes. The variable count at offset 41 is one, the ID
at 42 is zero and the f32 at 43 precedes the ordinary three-byte trailer.
`PlayerPacket` reads the variable list independently of `Prediction`.
Both relays change only the local slot 0 to OnlineID 4. Accept 50 and
55 bytes for this prediction and require the variable list to fit exactly.

## Remote movement

In the second two-player capture on 2026-12-22, frame 4163 carried
a 42-byte idle report with local slot 0 from the second client. Frame
4165 delivered the same report to the first client with OnlineID 4.
Only bytes 3–4 changed. Both records used reliable ordered delivery on
channel 5. Their transport indices belonged to separate connections.
In the other direction, each pair of game bodies was identical because
the first player's OnlineID was 0. All five combinations captured on
the client were also seen on the server relay.

| Client frame | Server frame | Prediction | Variables | Bytes |
| ---: | ---: | ---: | --- | ---: |
| 5832 | 5833 | 0 | IdleSpeed | 42 |
| 6189 | 6193 | 0 | WalkInjury, WalkSpeed | 47 |
| 12435 | 12436 | 1 | WalkInjury, WalkSpeed | 47 |
| 15489 | 15490 | 2 | WalkInjury, WalkSpeed | 55 |
| 16250 | 16251 | 1 | IdleSpeed | 42 |

Through frame 20074 of this recording, all 708 server reports matched
an earlier report from the other client byte for byte after the OnlineID.
Once each stream began, the longest observed gaps between reports for
OnlineIDs 4 and 0 were approximately 0.823 and 0.811 seconds respectively.
No separate unreliable update appeared in that interval.

The Build 42.23.0 `PlayerPacket.processServer` forwards a report to other
fully connected observers. For ordinary players the sender must be visible
and within the observer's range. `GameServer.receivePlayerConnect` and
`UdpConnection.isRelevantTo` use a square around the observer. Each absolute
horizontal difference in tiles must be at most
`8 × (floor(chunkGridWidth / 2) + 2)`. The observer's width is clamped to
12 through 20. The sender does not get its own movement back. The
reference server also forwards reliable updates to an observer with a
higher role position or the default admin role, even outside this square.

`ConnectionPlayer.parse` resolves the local slot against the sender's
connection before serialization. The forwarded i16 identifies the moving
player by OnlineID (0 through 1023). A client cannot choose this identity.
The predicted motion, animation fields and state flags belong to that
player's rendering. They are separate from the server's admission decision.

On the receiving client, `PlayerPacket.processClient` looks up the OnlineID
registered by [ConnectedPlayer](game-007-ConnectedPlayer.md). If the player
is unknown, the client sends [PlayerDataRequest](game-015-PlayerDataRequest.md).
A living player entering a loaded square is added to the cell's
object list and can cause the same request.
The client removes a player from the scene when the square is unloaded.

`GameClient.rememberPlayerPosition` refreshes a remote player's last update
time. `timeoutRemotePlayers` removes the player after more than 5000 ms
without a refresh. Stationary reports matter even when the coordinates
do not change. `NetworkPlayerAI.set` resets its reliable update timer to
600 ms. `PlayerPacketReliable` uses reliable ordered delivery on channel 5.
The separate `PlayerPacketUnreliable` declares unreliable sequenced delivery
on the same channel, but the inspected player update selection only returns
the reliable kind or no packet. On the reference server, the periodic
silent-player check in `GameServer` clears the moving flag after at least
one second without input. After more than two seconds it can send a
reliable report for a living player on foot.

**UNVERIFIED** on the wire here are climbing, vehicle hits,
secondary slots, disconnected players and the separate unreliable update
(ID 14). Neither A nor B contains a client update with ID 14. These
variants cannot supply a position through this decoder.

## Ruzoid loopback check

During the [two-client run](game-007-ConnectedPlayer.md#two-stock-clients-on-ruzoid)
on 2026-12-22, Ruzoid sent 123 reports for online ID 0 to the second
client and 131 for ID 4 to the first. Each of the 254 reports matched
the other client's preceding input from offset 5 to the end. This
comparison allows for coalescing and for a newer input arriving between
the simulation tick and the socket flush. Both clients sent slot zero.
Neither received an echo of its own reports. Observed lengths were 42,
47 and 55 bytes, including 22 pathfinding reports after a walk command.
After reconnection another 50 reports for ID 0 and 47 for ID 4 matched
their respective source reports. Animation accuracy under high latency
or packet loss remains **UNVERIFIED**.

### Running during a timed action

`PlayerPacket.parse/write` reads and writes `booleanVariables` as a big-endian
short after the optional waypoint. `NetworkPlayerVariables.getBooleanVariables`,
`OrdinalShortFlag.flag` and `ShortFlags` assign the two masks `0x0008` and
`0x0010`. The observer retains all bits. The tick uses an accepted report
with either mask to interrupt an unsubmitted [self-bandage](game-122-NetTimedAction.md).
These client flags cannot establish movement authority. The independent
position budget still applies. Interrupting a treatment by running on a live
client remains **UNVERIFIED**.

[Fixture tests](../../../crates/protocol/tests/movement.rs) · [Reference joins](README.md#evidence-and-units)

## Movement collision

The tick checks the reported position, never the predicted waypoint, against
the previous authoritative XYZ, session generation and movement credit. It
sweeps the segment across the [base geometry](../../COLLISION.md) and committed
objects before accepting the report. Seated travel has a different owner.
Only [a checked state entry](../../COLLISION.md#a-single-controlled-crossing) can
permit one supported climb through a normally impassable edge.
A blocked on-foot step cannot change the saved position, animation, visibility
or treatment state. A private [223](game-223-Teleport.md#blocked-step) can
return the owner to the last accepted position. The client layout and
observer delivery are unchanged. Live correction timing is **UNVERIFIED**.
