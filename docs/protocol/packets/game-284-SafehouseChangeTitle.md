# SafehouseChangeTitle

[Packet index](README.md) · Game ID 284 · `86 01 1c` · **Client → server**

## Build 42.23.0 reference layout

The client requests a rename. The server updates the title and broadcasts
[SafehouseSync](game-288-SafehouseSync.md).

i32 safehouse ID through SafehouseID and UTF new title.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseChangeTitle` and
SafehouseChangeTitlePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
