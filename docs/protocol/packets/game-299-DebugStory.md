# DebugStory

[Packet index](README.md) · Game ID 299 · `86 01 2b` · **Client → server**

## Build 42.23.0 reference layout

An authorized debugger requests a named story. The server resolves the square and
invokes the selected vehicle or zone story generator.

Three f32 tile coordinates X, Y, Z through Square and Position, i32 kind (0 vehicle
or 1 zone) and UTF story name.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.DebugStory` and DebugStoryPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
