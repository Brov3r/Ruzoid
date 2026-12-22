# SyncItemDelete

[Packet index](README.md#game-packets) · Game ID 128 · `86 00 80` · **Server to client**

## Source-derived layout

The server reports item deletion. The inherited handler removes the listed IDs and updates the
explored state and any vehicle capacity information.

Fields after the three-byte envelope are big-endian.

[Container reference](game-127-ReplaceInventoryItemInContainer.md), i16 instance count and one
i32 ID per removed item. The local limit is 256 IDs.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncItemDelete`, `SyncItemDeletePacket`,
`RemoveInventoryItemFromContainerPacket.write and processClient`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
