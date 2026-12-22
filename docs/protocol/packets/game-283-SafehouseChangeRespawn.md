# SafehouseChangeRespawn

[Packet index](README.md) · Game ID 283 · `86 01 1b` · **Client → server**

## Build 42.23.0 reference layout

The client changes a member's respawn preference. The server updates the respawn
list and broadcasts [SafehouseSync](game-288-SafehouseSync.md).

i32 safehouse ID, UTF username through SafeHousePlayer and bool remove respawn
entry.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseChangeRespawn` and
SafehouseChangeRespawnPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
