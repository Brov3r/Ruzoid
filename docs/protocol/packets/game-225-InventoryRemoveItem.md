# InventoryRemoveItem

[Packet index](README.md) · Game ID 225 · `86 00 e1` · **Client → server**

## Build 42.23.0 reference layout

A privileged caller requests deletion. The server resolves the item recursively,
removes equipment references and sends a container removal.

i16 target OnlineID and i32 item instance ID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.InventoryRemoveItem` and
InventoryRemoveItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
