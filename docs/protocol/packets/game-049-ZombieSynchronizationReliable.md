# ZombieSynchronizationReliable

[Packet index](README.md#two-player-observations) · Game ID 49 · `86 00 31` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 78 | 6–1662 | 9 | R | 456 | 17000 |
| N | Server | 144 | 6–2048 | 72 | R | 140 | 47643 |

Reference: `PacketTypes.PacketType.ZombieSynchronizationReliable` and `ZombieSynchronizationReliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Deliver reliable zombie state to observers. The same neighbor flag and i16 list as [48](game-048-ZombieSynchronizationUnreliable.md) arrive through reliable delivery. The client resolves missing and existing zombies by ID.

**UNVERIFIED** — All update combinations and the transition between reliable and routine sends.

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

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieSynchronizationReliable` and
`ZombieSynchronizationReliablePacket`, with ZombieSynchronizationPacket, ZombiePacket,
ObjectIDShort, PFBData and PathFindBehavior2.Goal. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
