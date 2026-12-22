# ConstructedZone

[Packet index](README.md) · Game ID 242 · `86 00 f2` · **Both directions**

## Build 42.23.0 reference layout

One side reports construction. Both receivers look up the zone at the supplied
position and mark it as containing construction if present.

Three i32 tile coordinates X, Y and floor Z.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ConstructedZone` and GameClient
and GameServer receiveConstructedZone.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
