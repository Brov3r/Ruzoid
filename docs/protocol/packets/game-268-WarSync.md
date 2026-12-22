# WarSync

[Packet index](README.md) · Game ID 268 · `86 01 0c` · **Server → client**

## Build 42.23.0 reference layout

The server publishes war state. The client removes an ended war or updates the
corresponding entry and reports a war update.

The [war identifiers and state](game-267-WarStateSync.md) from WarStateSyncPacket
followed by an i64 server timestamp in milliseconds.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.WarSync` and WarSyncPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
