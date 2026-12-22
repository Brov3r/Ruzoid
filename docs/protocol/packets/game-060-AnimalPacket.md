# AnimalPacket

[Packet index](README.md) · Game ID 60 · `86 00 3c` · **Both directions**

## Reference layout

The declared sender paths accept animal state. AnimalUpdatePacket embeds this record for
movement and simulation. Standalone dispatch remains UNVERIFIED.

The state starts with u16 flags, u8 variables, u8 state ordinal and u8 location.
Location 1 appends i8 hutch nest and position. Location 2 appends i16 vehicle.
Prediction follows the [player prediction layout](game-014-PlayerUpdateUnreliable.md).
Flag 2 adds UTF idle action, 4 adds UTF type and breed, either adds i32 square X/Y and
i8 floor. Location 4 ends here. Remaining options in order are 32 f32 milk and i64 last
milking, 64 f32 wool, 128 i8 acceptance, 16 i32 pregnancy time, 256 UTF name, 512 i16
mother, 1024 f32 maximum milk, 2048 i32 fertilization time and 4096 i8 last
impregnation. Finally i32 age, f32 weight and four i8 stress, thirst, hunger and health
values. Resource scales and time units remain UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalPacket` and `AnimalPacket`,
with Prediction, NetworkVariables.ZombieState and AnimalUpdatePacket. Multibyte fields
are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
