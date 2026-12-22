# ForagePool

[Packet index](README.md) · Game ID 31 · `86 00 1f` · **Server → client**

## Reference layout

The server supplies a zone's icons to a searching client. The client raises
OnForagePool.

i16 player, UTF zone ID and a version-253 table. An i32 pair count precedes tagged keys
and values. A u8 tag of 0 carries UTF and 1 carries f64. Values also support 2 for a
nested table and 3 for a boolean. The codec permits eight table levels and 4096 pairs
per table and executes nothing.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.ForagePool` and
`ForagePoolPacket`, with KahluaTableImpl.save. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
