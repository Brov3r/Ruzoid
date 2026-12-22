# PlayerDropHeldItems

[Packet index](README.md) · Game ID 33 · `86 00 21` · **Client → server**

## Reference layout

A client drops or throws held items. The server selects the held item using the flags
and invokes the corresponding action.

i16 player, i32 X/Y and i8 Z in tiles, then u8 flags. Values 1, 2 and 3 select primary,
secondary and both hands. Value 5 throws the primary item and appends the target i32 X/Y
and i8 Z.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

After processing this request the server sends [Equip](game-019-Equip.md)
to relevant clients.

Build 42.23.0 sources include `PacketTypes.PacketType.PlayerDropHeldItems` and
`PlayerDropHeldItemsPacket`, with PlayerDropHeldItemsPacket.Flags and OrdinalByteFlag.
Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
