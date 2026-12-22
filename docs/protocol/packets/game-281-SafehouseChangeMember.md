# SafehouseChangeMember

[Packet index](README.md) · Game ID 281 · `86 01 19` · **Client → server**

## Build 42.23.0 reference layout

The client requests removal of a non-owner. The server removes the member and
refreshes the safehouse chat.

i32 safehouse ID and UTF username through SafeHousePlayer.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseChangeMember` and
SafehouseChangeMemberPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
