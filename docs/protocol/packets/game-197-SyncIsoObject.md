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
checks this suffix, including that the parts flag is false. Ruzoid has
no authoritative door record at that address. The live server discards
these reports before dispatch, without trusting claimed health, changing
locks, broadcasting or issuing a success reply.

**UNVERIFIED** on the wire here are garage-door parts, recipient
handling and other class-specific suffixes.
