# VariableSync

[Packet index](README.md) · Game ID 26 · `86 00 1a` · **Both directions**

## Reference layout

The client updates a character variable. The server applies the variable and relays it
to observers, who update the corresponding player.

i16 player and UTF key, followed by a u8 type and its value. Type 0 uses UTF, 1 a
boolean and 2 an f32.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.VariableSync` and
`VariableSyncPacket`, with VariableSyncPacket.VariableType and ByteBufferWriter.putEnum.
Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
