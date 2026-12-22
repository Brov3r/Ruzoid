# AnimalEvent

[Packet index](README.md) · Game ID 63 · `86 00 3f` · **Both directions**

## Reference layout

A peer reports an animal event. Receivers update alert state, fence climbing or eating
behavior.

u8 event (0 alerted, 1 climb fence, 2 eating), i16 animal and alerted target IDs, three
f32 tile coordinates, UTF parameter and alerted boolean.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalEvent` and
`AnimalEventPacket`, with AnimalEventPacket.EventType. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
