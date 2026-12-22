# Drink

[Packet index](README.md#game-packets) · Game ID 91 · `86 00 5b` · **Client to server**

## Source-derived layout

The client reports drinking. The server resolves the connection slot and reduces thirst by the
amount. This message does not identify a source item.

Fields after the three-byte envelope are big-endian.

i8 local player index and f32 amount in thirst-stat units.

Build 42.23.0 sources include `PacketTypes.PacketType.Drink`, `GameServer.receiveDrink`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
