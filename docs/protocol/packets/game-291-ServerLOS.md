# ServerLOS

[Packet index](README.md) · Game ID 291 · `86 01 23` · **Both directions**

## Build 42.23.0 reference layout

A client sends or echoes a visibility probe. The server evaluates line of sight from
its primary player to the supplied square and emits local diagnostics.

u8 command type followed by three i32 tile coordinates X, Y, Z. The specific type
meanings are UNVERIFIED.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ServerLOS` and ServerLOSPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
