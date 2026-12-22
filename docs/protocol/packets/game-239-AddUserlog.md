# AddUserlog

[Packet index](README.md) · Game ID 239 · `86 00 ef` · **Client → server**

## Build 42.23.0 reference layout

An administrator records a note. The server appends an entry with the authenticated
author and amount one.

UTF username, log category and entry text.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.AddUserlog` and AddUserlogPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
