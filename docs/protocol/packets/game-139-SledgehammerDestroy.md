# SledgehammerDestroy

[Packet index](README.md#game-packets) · Game ID 139 · `86 00 8b` · **Both directions**

## Source-derived layout

The client requests destruction. The server requires UseDebugContextMenu and the sledgehammer
destruction option before removing the object and relaying to relevant clients. Clients apply
the removal.

Fields after the three-byte envelope are big-endian.

Square coordinates and i16 square-object index.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

Build 42.23.0 sources include `PacketTypes.PacketType.SledgehammerDestroy`,
`SledgehammerDestroyPacket`, `RemoveItemFromSquarePacket.write and processClient`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
