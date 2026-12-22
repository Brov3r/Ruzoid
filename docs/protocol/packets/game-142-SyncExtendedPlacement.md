# SyncExtendedPlacement

[Packet index](README.md#game-packets) · Game ID 142 · `86 00 8e` · **Both directions**

## Source-derived layout

The client requests a placement adjustment. The server resolves the item and distributes changes
nearby. The recipient updates the world item's placement.

Fields after the three-byte envelope are big-endian.

Square coordinates, i32 item ID, three f32 offsets X, Y, Z within the tile and three f32
rotations around those axes in degrees. The supported ranges are 0–1 and 0–360 respectively.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncExtendedPlacement`,
`SyncExtendedPlacementPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
