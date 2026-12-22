# AddObjectToMap

[Packet index](README.md#game-packets) · Game ID 130 · `86 00 82` · **Both directions**

## Source-derived layout

A client with AddItem capability can request object creation. The server checks the sprite and
square, creates the object, recomputes neighbors and informs nearby clients. The client raises a
tile-object event.

Fields after the three-byte envelope are big-endian.

Three f32 tile coordinates and UTF sprite name.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.AddObjectToMap`, `AddObjectToMapPacket`,
`Square.write, Position.write`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
