# WorldMessage

[Packet index](README.md#game-packets) · Game ID 112 · `86 00 70` · **Client to server**

## Source-derived layout

The registered server path checks the mute state, shortens messages to 256 Java characters and
forwards the text. A client handler also exists, but generic client dispatch is not registered.
The declared capability is WorkWithUserlog. The claimed name cannot authenticate the sender.

Fields after the three-byte envelope are big-endian.

UTF claimed username followed by UTF message.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.WorldMessage`, `WorldMessagePacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
