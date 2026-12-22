# AnimalOwnership

[Packet index](README.md) · Game ID 59 · `86 00 3b` · **Server → client**

## Reference layout

The server assigns animal simulation ownership. The client also removes deleted animals.

Two lists, first owned then deleted. Each has an i32 count and that many i16 online IDs.

The reference codec limits each list to 4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalOwnership` and
`AnimalOwnershipPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
