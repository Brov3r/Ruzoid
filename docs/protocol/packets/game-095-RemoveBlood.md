# RemoveBlood

[Packet index](README.md#game-packets) · Game ID 95 · `86 00 5f` · **Both directions**

## Source-derived layout

The client requests blood removal on the resolved tile. The server changes the square and relays
the same scope to other relevant clients. Recipients remove the indicated stains.

Fields after the three-byte envelope are big-endian.

Three f32 square coordinates X, Y, Z in tiles and bool walls only.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

Build 42.23.0 sources include `PacketTypes.PacketType.RemoveBlood`, `RemoveBloodPacket`,
`Square.write, Position.write`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
