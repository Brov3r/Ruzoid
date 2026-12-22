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

Both directions. Three i32 tile coordinates and four bytes for square object index, presence, state and class identify the update. Only the fixed form without extra class state is supported. GameServer.receiveSyncIsoObject checks the square, object and synchronization setting. The client updates the matching object. Class-specific suffixes are unsupported.

Source: `PacketTypes.PacketType.SyncIsoObject` and `GameServer::receiveSyncIsoObject, GameClient::receiveSyncIsoObject`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
