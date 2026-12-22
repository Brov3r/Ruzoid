# PlayerUpdateUnreliable

[Packet index](README.md) · Game ID 14 · `86 00 0e` · **Both directions**

## Reference layout

A player reports motion and the server publishes an observer update. The receiver
applies prediction and movement variables.

i16 player, prediction, i16 state bits, u8 count (0-2) of u8 variable ordinal and f32
value pairs, disconnected boolean and i16 hit vehicle. Prediction contains u8 type, f32
tile X/Y/Z, facing, movement angle and speed, i8 distance in eighths of a tile, and f32
path X/Y only for type 2. Compare [13](game-013-PlayerUpdateReliable.md).

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

Build 42.23.0 sources include `PacketTypes.PacketType.PlayerUpdateUnreliable` and
`PlayerPacketUnreliable`, with PlayerPacket, Prediction and PlayerVariables. Multibyte
fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
