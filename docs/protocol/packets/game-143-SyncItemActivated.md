# SyncItemActivated

[Packet index](README.md#game-packets) · Game ID 143 · `86 00 8f` · **Both directions**

## Source-derived layout

The client reports an activation change. The server checks the item, applies activation and
relays the result. Recipients can play a sound.

Fields after the three-byte envelope are big-endian.

i16 actor, i32 item ID, bool activated and i32 uses.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncItemActivated`,
`SyncItemActivatedPacket`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
