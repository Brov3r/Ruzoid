# GameCharacterAttachedItem

[Packet index](README.md) · Game ID 25 · `86 00 19` · **Both directions**

## Reference layout

A client changes an attachment. The server resolves the item and updates the character.
Other clients change the remote attachment.

The moving reference consists of u8 kind and i16 ID. Kinds 1, 6 and 7 append the square
(i32 X/Y and i8 Z in tiles). Other defined kinds cover none, player, zombie, animal and
vehicle. UTF slot follows. For client removal the reference codec accepts undefined
container byte 0 with i32 item -1. A player inventory uses byte 7, i16 owner and i32
item. Server removal uses false for item presence. Serialized nonempty replies remain
UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.GameCharacterAttachedItem` and
`GameCharacterAttachedItemPacket`, with MovingObject and ContainerID. Multibyte fields
are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
