# ChunkObjectStateResponse

[Packet index](README.md#two-player-observations) · Game ID 215 · `86 00 d7` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 194 | 20–478 | 37 | R | 490 | 11021 |
| N | Server | 121 | 20–478 | 32 | R | 4169 | 47719 |

Reference: `PacketTypes.PacketType.ChunkObjectStateResponse`. Observed sizes are samples, not protocol limits.

## Interpretation

Return chunk object state. Two short chunk coordinates precede the state block passed to the chunk loader. Compare the list request in packet 216. A reply is conditional on actual object state.

**UNVERIFIED** — Per-object state encoding and revision checks.

## Build 42.23.0 reference layout

Server to client. Two i16 chunk coordinates precede records terminated by i16 minus one. Each record contains i16 packed square (x + 8y + 64z), i16 object index, i32 object name hash, positive i16 byte size and exactly that many state bytes. IsoChunk.loadObjectState applies the state only when the index and class match. The binary state depends on the object class.

Source: `PacketTypes.PacketType.ChunkObjectStateResponse` and `GameClient::receiveChunkObjectState`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
