# SafehouseInvite

[Packet index](README.md) · Game ID 279 · `86 01 17` · **Both directions**

## Build 42.23.0 reference layout

The owner invites another player. The server records the invitation and forwards it.
The recipient client displays the prompt.

i32 safehouse ID, UTF invited username and UTF owner through SafehouseInvite,
SafeHousePlayer and SafehouseID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseInvite` and
SafehouseInvitePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
