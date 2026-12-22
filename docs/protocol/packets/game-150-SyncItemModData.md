# SyncItemModData

[Packet index](README.md#game-packets) · Game ID 150 · `86 00 96` · **Server to client**

## Source-derived layout

The server synchronizes custom item fields. The client resolves the item inside the container
before loading the table into that item.

Fields after the three-byte envelope are big-endian.

[Container reference](game-127-ReplaceInventoryItemInContainer.md), i32 item ID and a table of
item mod data.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncItemModData`, `SyncItemModDataPacket`,
`KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
