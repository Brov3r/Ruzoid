# ForageItemFound

[Packet index](README.md) · Game ID 29 · `86 00 1d` · **Client → server**

## Reference layout

A client reports a forage find. The server raises OnItemFound.

i16 player, UTF item type and f32 amount. A report alone grants no items.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.ForageItemFound` and
`ForageItemFoundPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
