# ZombieSynchronizationUnreliable

[Packet index](README.md#two-player-observations) · Game ID 48 · `86 00 30` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 214 | 6–1709 | 51 | R U | 509 | 16893 |
| N | Server | 3658 | 6–2086 | 300 | R U | 11 | 48017 |

Reference: `PacketTypes.PacketType.ZombieSynchronizationUnreliable` and `ZombieSynchronizationUnreliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Deliver ordinary zombie state to observers. A boolean indicates a neighboring player. An i16 count and conditional ZombiePacket records follow as in [46](game-046-ZombieSimulationUnreliable.md). The receiver applies snapshots to remote zombies.

**UNVERIFIED** — All change masks and prediction corrections.

## Reference layout

The server distributes zombie states. The client updates nearby zombies.

A neighbor-player boolean and i16 count precede the updates. Each entry begins with i16
zombie, u8 mask, f32 X/Y in tiles, i32 outfit, i16 health and u8 walk type. Read mask 8
for i16 state bits, 64 for i8 floor, 2 for i16 target, time since seeing flesh and
target angle. Always read f32 direction in radians. Mask 4 adds i16 speed modifier, u8
prediction, f32 actual X/Y and i8 Z. Mask 1 adds u8 state, 32 adds i16 body ID and u8
type 4. Mask 16 adds u8 path goal (0 none, 1 with i16 player, 2 or 3 with f32 XYZ). Mask
128 adds i16 grappler and UTF grapple type. An i32 skin texture index ends each entry.
Health, time and speed scaling remain UNVERIFIED.

The reference codec limits each list to 4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieSynchronizationUnreliable`
and `ZombieSynchronizationUnreliablePacket`, with ZombieSynchronizationPacket,
ZombiePacket, ObjectIDShort, PFBData and PathFindBehavior2.Goal. Multibyte fields are
big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
