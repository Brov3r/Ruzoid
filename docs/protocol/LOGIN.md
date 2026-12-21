# First game Login exchange

Target [Build 42.23.0](VERSION.md), direct IPv4 with Steam disabled. Frame
numbers use [the two official joins](RAKNET.md). Offsets are zero-based in a
**complete reassembled game message**, including `86` and its two-byte
big-endian ordinal. All following numeric fields are big-endian. UTF strings
use a nonnegative signed 16-bit byte count followed by exactly that many
UTF-8 bytes. The local decoder rejects invalid UTF-8.

## Client Login

A8 and B11 each put this 86-byte message in the third ordered record on
channel zero, order index 2, starting at UDP payload offset 133.

| Offset | Captured size | Field |
| --- | ---: | --- |
| 0 | 3 | `86 00 01` |
| 3 | 2 + 6 | Username |
| 11 | 2 + 60 | Private credential string |
| 73 | 2 + 7 | Client version `42.23.0` |
| 82 | 4 | Authentication type `1` |

The positions above describe the samples. Read the lengths instead of
assuming a fixed username width. The reference trims leading and trailing
characters through U+0020. The official server checks the version and
consults its account database. Neither successful trace contains an
AccessDenied message. See [password admission](AUTHENTICATION.md) for
the credential format, server-side checks and four captured denials.
Never persist an unprotected credential, log the strings or copy the
raw Login to a fixture.

## Server response

No separate game Login success ordinal occurs in either trace. Before the
first game response there is a voice control reply in A19/B21. It belongs to
the separate `2c` request. The game response consists of reliable unordered
messages. RakNet ACKs and latency probes continue independently.

| Frames A | Frames B | Message | Bytes including game prefix |
| --- | --- | --- | ---: |
| 21–33 | 23–35 | SpawnRegion 1 | 16,778 |
| 34–46 | 36–48 | SpawnRegion 2 | 16,718 |
| 47–59 | 50–61 | SpawnRegion 3 | 16,714 |
| 60–72 | 62–74 | SpawnRegion 4 | 16,778 |
| 73–204 | 76–206 | RequestData for ConnectionDetails | 130 × 1,041 and 1 × 290 |
| 206 | 208 | Client's short RequestData message | 5 |

Each `86 00 75` has a one-based 32-bit region index at offset 3 and a
serialized table from offset 7. Corresponding tables are byte-identical.
Each message uses 12 RakNet fragments (`50`). The game layer has no separate
fragment header for this message.

ConnectionDetails uses **131 server messages**, plus one client message.
The server sends `86 00 2b 03 00`, followed at offsets 5, 9 and 13 by three
32-bit integers giving the total size, byte offset and part size. Payload
starts at 17. Both runs cover [0, 133393) without gaps or overlaps. Offsets
advance by 1,024 and the final 273 bytes start at 133,120. Each part is a
complete `40` record. Two can share the last datagram. The observed client
message is exactly `86 00 2b 03 00` without any integers. Decode by direction.
**UNVERIFIED** — its purpose. The Java PartDataACK ordinal is 4 and its
204,800-byte threshold is above this transfer. Do not equate this message
with either that ACK or a RakNet ACK.

### ConnectionDetails contents

In each reconstructed block the first seven bytes carry the non-coop flag,
32-player capacity, absent host details and slot zero. Role data occupies
[7,59), followed by the UTF map name ending at offset 74. There are zero
mods, the three 32-bit start coordinates (10745, 9412, 0), then 138 public
UTF option pairs. Sandbox data starts at 4104. Reference readers then consume
time, erosion, global objects, reset ID, poisonous foods and the world
dictionary. Only seven bytes differ between the two 133,393-byte blocks
(at offsets 11331, 11332, 11443, 11444, 11502, 11800 and 11823).
See [world setup](WORLD.md) for the seven differences, field boundaries
and generation of the two server messages.

## Next client request

| Milestone | A | B |
| --- | --- | --- |
| Server logs sending connection details | 22:10:52.186 | 22:16:56.966 |
| Client logs receiving connection details | 22:10:52.216 | 22:16:56.996 |
| First profile request relative to Login | +33.449 s | +14.013 s |
| Slot 0 request `86 00 04 00` | 304 | 236 |
| Slot 0 response | 306, absent | 238–240, present |
| Slot 1 request `86 00 04 01` | absent | 242 |
| Slot 1 response | absent | 244, absent |
| LoginQueueRequest | 316 | 246 |

The request is an ordered message on channel zero with a one-byte player
slot. The response starts with a presence flag and slot. The absent case
ends there. The 4,028-byte B response additionally contains coordinates,
world version, death flag, a private UTF name and a length-prefixed 3,994-byte
player block. Never use that block as a test response. See [profile enumeration](PROFILE.md).

Cross-checks under `.decompiled/zombie/` include `network/PacketTypes.java`,
`core/network/ByteBufferReader.java`, `network/packets/connection/LoginPacket.java`,
`network/GameServer.java` (`receiveClientConnect`), `network/ConnectionDetails.java`,
`characters/Role.java`, `network/packets/RequestDataPacket.java`,
`network/RequestDataManager.java`, `gameStates/ConnectToServerState.java`
and `network/packets/connection/LoadPlayerProfilePacket.java`.

## Verification on 2026-12-21

The in-memory Rust codec check processed 138 complete messages from each
reference join, from Login through the first profile request. All 270 server
responses matched the captured game envelopes byte for byte after decoding
and re-encoding. Only the envelope boundaries and metadata are interpreted.

The stock Build 42.23.0 client used the isolated no-Steam profile against
Ruzoid on IPv4 loopback port 16261. Local timestamps are from the client
connection log, console and Ruzoid log. No official server was involved.

| Time | Source | Milestone |
| --- | --- | --- |
| 22:58:17.034 | Client | RakNet connection accepted |
| 22:58:17.037 | Client | Sent Login |
| 22:58:17.039 | Ruzoid | Validated the open test Login format |
| 22:58:17.378 | Ruzoid | Finished 135 game messages in 179 data datagrams |
| 22:58:17.395 | Client | Received ConnectionDetails, reported 361 ms since transport acceptance |
| 22:58:17.428 | Client | Moved from CheckMods to Finish |
| 22:58:32.703 | Client | `connect-state-finish` with `lua-connected` |
| 22:58:32.711 | Ruzoid | Received slot-zero LoadPlayerProfile, acknowledged the datagram and exited successfully |
| 22:58:42.722 | Client | Reported connection loss after process exit |

This verifies the response through the profile lookup even without the
separate voice reply. The client did not receive any profile response.
**UNVERIFIED** — other world layouts,
voice functionality, queue admission, character loading and world entry.

These historical results used a private snapshot. The [persistent server](../SERVER.md)
does not load snapshots or admit players through this path.
