# PlayerConnect

[Packet index](README.md) · Game ID 6 · `86 00 06` · **Client → server**

Request entry with a saved character and the client’s chunk grid width.

After loading, the server resolves the authenticated slot and checks it is
free. The observed local response is [ConnectedPlayer](game-007-ConnectedPlayer.md).

## Incoming PlayerConnect

After [LoginQueueDone](game-003-LoginQueueDone.md), both official no-Steam joins sent the
same four client messages in one 80-byte `84` datagram. The relevant
frames are A689 for a new character and B580 after restoring the character.
Offsets are decimal and half-open, measured from the first UDP payload
byte. Each game body includes `86` and a big-endian two-byte ordinal.

| Record offset | Body range | Record flag | Ordinal | Message | Client fields after the game header |
| ---: | --- | --- | --- | --- | --- |
| 4 | [10, 29) | `40` | `0064` | [TimeSync](game-100-TimeSync.md) | Two BE i64 values, client time in nanoseconds and zero |
| 29 | [35, 51) | `40` | `00d1` | [SyncPerks](game-209-SyncPerks.md) | Slot byte followed by BE i32 Sneak, Strength and Fitness levels |
| 51 | [61, 66) | `60` | `0006` | PlayerConnect | Slot byte and signed chunk grid width byte |
| 66 | [72, 80) | `40` | `00d2` | [SyncEquippedRadioFreq](game-210-SyncEquippedRadioFreq.md) | Slot byte and BE i32 frequency count, zero in both samples |

The `PlayerConnect` body is exactly `86 00 06 00 0d` in both joins.
Its reliable index is 34 in A and 30 in B. Both use ordering index 8
on channel zero. The other three messages are reliable unordered.
`GameClient.sendPlayerConnect` initiates these sends together. The
observed datagram order does not impose a required processing order
across different delivery modes.

`ConnectPacket` writes the local player index and `IsoChunkMap.chunkGridWidth`.
`GameServer.receivePlayerConnect` accepts a vacant index from 0 to 3
and uses the signed width clamped to 12 through 20 chunks. Both joins
used slot 0 and width 13. The reference derives its relevance range from
half the effective width rounded down, plus two. It looks up the saved
character through the authenticated connection and slot. The request
supplies no account identifier, position, online ID or character bytes.
Admission and duplicate-slot checks belong to the server session.
Ruzoid waits for the world loop to admit the stored character, sends
the [server channel setup](game-269-InitPlayerChat.md) and then sends the local
[ConnectedPlayer reply](game-007-ConnectedPlayer.md).

Ruzoid supports the primary slot only. Width normalization follows
the signed-byte server rule. **UNVERIFIED** on the wire are other
slot indices, widths beyond the observed 13, nonempty radio lists
and initial time requests with a nonzero server reading.

### Following client traffic

The first subsequent client game message is `ChunkObjectStateRequest`
in A691 and B583, before the server's `ConnectedPlayer` in A697 and
B586. The client then requests `ScoreboardUpdate` and `GetModData`
in A701 and B589 and sends `SyncRadioData` in A702 and B591.
`PlayerUpdateReliable` starts in A710 and B611. These messages have
separate envelopes. **UNVERIFIED** — which follow-up replies are
required to remain in a playable session with Ruzoid.

### Request fixtures

The four `connect-*.bin` input fixtures retain the individual game
bodies from A689, cross-checked against B580. The time reply comes
from A693 and was compared with B582. Both client timestamps were
replaced by the same synthetic integer and the server timestamp by
a different synthetic integer. The remaining fields in these small
messages contain only the primary slot, grid width, starting levels
and empty radio count. No transport identifiers or player data from
other records are included.

[Fixture tests](../../../crates/protocol/tests/connect.rs) · [Reference joins](README.md#evidence-and-units)
