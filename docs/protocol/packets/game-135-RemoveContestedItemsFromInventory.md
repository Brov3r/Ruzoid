# RemoveContestedItemsFromInventory

[Packet index](README.md#game-packets) · Game ID 135 · `86 00 87` · **Server to client**

## Source-derived layout

The server orders removal of contested inventory entries. The client searches the inventories of
living local players recursively and removes matching items.

Fields after the three-byte envelope are big-endian.

i16 count and one i32 instance ID per contested item. The local limit is 1–256 IDs.

Build 42.23.0 sources include `PacketTypes.PacketType.RemoveContestedItemsFromInventory`,
`RemoveContestedItemsFromInventoryPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
