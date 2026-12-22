# ReadAnnotedMap

[Packet index](README.md#game-packets) · Game ID 98 · `86 00 62` · **Client to server**

## Source-derived layout

Reading an annotated map prompts the client to identify a stash. The server passes that name to
the building stash preparation routine.

Fields after the three-byte envelope are big-endian.

UTF stash name.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ReadAnnotedMap`, `ReadAnnotedMapPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
