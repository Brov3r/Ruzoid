# ZombieDeleteOnClient

[Packet index](README.md) · Game ID 50 · `86 00 32` · **Server → client**

## Reference layout

The server lists deleted zombies relevant to a client. The receiver removes any that are
still present.

i16 count followed by one i16 online ID per zombie.

The reference codec limits each list to 4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieDeleteOnClient` and
`ZombieDeleteOnClientPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
