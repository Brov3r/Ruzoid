# GlobalModDataRequest

[Packet index](README.md#game-packets) · Game ID 148 · `86 00 94` · **Client to server**

## Source-derived layout

The client requests one named global table. The server sends
[GlobalModData](game-147-GlobalModData.md) to the requester, including a presence flag so a
missing table differs from an empty one.

Fields after the three-byte envelope are big-endian.

UTF tag naming the requested table.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.GlobalModDataRequest`,
`GlobalModDataRequestPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Named lookup

GlobalModDataRequestPacket.parse calls GlobalModData.receiveRequest.
Ruzoid has no registered global Lua tables. A primary in-world session
can ask for a nonempty tag of at most 256 UTF-8 bytes without controls.
The tick responds only to that session with the reliable missing form
of [147](game-147-GlobalModData.md#missing-table). This read shares
the list-query rate limit. Stock-client delivery is **UNVERIFIED**.
