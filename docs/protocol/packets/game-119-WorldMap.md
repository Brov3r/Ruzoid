# WorldMap

[Packet index](README.md#game-packets) · Game ID 119 · `86 00 77` · **Both directions**

## Source-derived layout

A client requests a symbol visibility change. The server checks modification rights and removes
the symbol from its shared set. The client handles removal or privatization in its map view.

Fields after the three-byte envelope are big-endian.

u8 command 4 (remove symbol) or 6 (make symbol private), then i32 symbol ID. Other commands have
separate layouts and are unsupported.

Build 42.23.0 sources include `PacketTypes.PacketType.WorldMap`, `WorldMapClient and
WorldMapServer send and receive methods`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
