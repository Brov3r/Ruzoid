# ReceiveContainerModData

[Packet index](README.md#game-packets) · Game ID 146 · `86 00 92` · **Both directions**

## Source-derived layout

The sender synchronizes container context. The receiver resolves the container and loads the
table. The server relays the data and the client raises OnContainerUpdate.

Fields after the three-byte envelope are big-endian.

[Container reference](game-127-ReplaceInventoryItemInContainer.md) and a table of parent mod
data.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ReceiveContainerModData`,
`ReceiveContainerModDataPacket`, `KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
