# MetaGrid

[Packet index](README.md#game-packets) · Game ID 111 · `86 00 6f` · **Server to client**

## Source-derived layout

The server publishes room lighting. The client checks the cell and room index before changing
that room.

Fields after the three-byte envelope are big-endian.

i16 meta-cell X, i16 meta-cell Y, i16 nonnegative room index and bool lights active.

Build 42.23.0 sources include `PacketTypes.PacketType.MetaGrid`, `MetaGridPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
