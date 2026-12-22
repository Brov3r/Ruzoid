# SafehouseChangeOwner

[Packet index](README.md) · Game ID 282 · `86 01 1a` · **Client → server**

## Build 42.23.0 reference layout

The client requests ownership transfer. The server checks membership and
eligibility, retains the former owner as a member, publishes
[SafehouseSync](game-288-SafehouseSync.md) and refreshes chat.

i32 safehouse ID and UTF proposed owner through SafeHousePlayer.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseChangeOwner` and
SafehouseChangeOwnerPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
