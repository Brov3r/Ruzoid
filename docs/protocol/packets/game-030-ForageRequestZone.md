# ForageRequestZone

[Packet index](README.md) · Game ID 30 · `86 00 1e` · **Client → server**

## Reference layout

A searching client requests a foraging zone. The server raises OnForageRequestZone.

i16 player and UTF focus.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.ForageRequestZone` and
`ForageRequestZonePacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
