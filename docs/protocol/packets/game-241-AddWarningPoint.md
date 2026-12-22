# AddWarningPoint

[Packet index](README.md) · Game ID 241 · `86 00 f1` · **Client → server**

## Build 42.23.0 reference layout

An administrator assigns a warning. The server records it and sends an online target
a world message.

UTF username, UTF reason and i32 number of warning points.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.AddWarningPoint` and
AddWarningPointPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
