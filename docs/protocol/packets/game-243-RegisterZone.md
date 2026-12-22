# RegisterZone

[Packet index](README.md) · Game ID 243 · `86 00 f3` · **Both directions**

## Build 42.23.0 reference layout

A peer registers or updates a zone. Both receivers update a matching type at the
tile or register a new rectangle.

UTF name and type, i32 X, Y, Z, width and height in tiles, i32 last-action timestamp
(unit UNVERIFIED).

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RegisterZone` and
RegisterZonePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
