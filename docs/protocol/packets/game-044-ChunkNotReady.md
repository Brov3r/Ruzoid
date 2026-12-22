# ChunkNotReady

[Packet index](README.md) · Game ID 44 · `86 00 2c` · **Server → client**

## Reference layout

The server identifies requests whose chunks are unavailable. GameClient dispatches each
request number directly to WorldStreamer.

An i32 count followed by i32 request numbers. The reference codec limits the list to
4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.ChunkNotReady` and
`ChunkNotReadyPacket`, with GameClient and WorldStreamer.receiveChunkNotReady. Multibyte
fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
