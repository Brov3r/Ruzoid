# InventoryUpdateItem

[Packet index](README.md) · Game ID 226 · `86 00 e2` · **Client → server**

## Build 42.23.0 reference layout

A privileged caller replaces an inventory item. The server searches the target
recursively by instance ID, replaces the old item in its container and broadcasts ID
127.

i16 target OnlineID, i32 byte size and one version-253 InventoryItem.saveWithSize
record. See [base item fields](game-220-AddItemInInventory.md) for the supported
subset.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.InventoryUpdateItem` and
InventoryUpdateItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
