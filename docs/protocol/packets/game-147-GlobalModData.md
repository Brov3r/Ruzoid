# GlobalModData

[Packet index](README.md#game-packets) · Game ID 147 · `86 00 93` · **Both directions**

## Source-derived layout

Either sender can supply a named table. The receiver raises OnReceiveGlobalModData with the
table or a false result for a missing name.

Fields after the three-byte envelope are big-endian.

UTF tag, bool present and a table if present. The false variant is a server response to
[GlobalModDataRequest](game-148-GlobalModDataRequest.md).

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.GlobalModData`, `GlobalModDataPacket`,
`GlobalModDataRequestPacket.parse, GlobalModData.receiveRequest`, `KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Missing table

GlobalModData.receiveRequest writes the original requested UTF tag
and a zero byte for an absent table. GlobalModDataPacket.parse raises
OnReceiveGlobalModData with false and does not read a pair count.
Ruzoid uses this reliable private response to
[148](game-148-GlobalModDataRequest.md#named-lookup). A client upload
cannot create a table. Positive replies and live UI behavior remain
**UNVERIFIED**.
