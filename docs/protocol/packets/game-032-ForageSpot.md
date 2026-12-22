# ForageSpot

[Packet index](README.md) · Game ID 32 · `86 00 20` · **Client → server**

## Reference layout

A client reports a spotted forage icon. The server raises OnForageSpot.

i16 player and UTF icon ID.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.ForageSpot` and
`ForageSpotPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
