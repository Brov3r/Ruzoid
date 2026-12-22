# ZombieSimulationUnreliable

[Packet index](README.md#two-player-observations) · Game ID 46 · `86 00 2e` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 214 | 341–2521 | 153 | R U | 557 | 17017 |
| N | Client | 3656 | 33–2085 | 320 | R U | 29 | 48022 |

Reference: `PacketTypes.PacketType.ZombieSimulationUnreliable` and `ZombieSimulationUnreliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report routine movement of client-simulated zombies. ZombieSimulationPacket starts a counted list with an i16 length. Each ZombiePacket identifies a zombie by i16 ID and selects changed fields with an update byte. Positions, outfit, health, flags and target depend on the update. The server needs to check simulation ownership before accepting state.

**UNVERIFIED** — All update masks, target references and authority transfers.

## Reference layout

The simulation owner sends a zombie batch to the server. The server resolves the
reported zombies for simulation updates.

An i16 count precedes the updates. Each entry begins with i16 zombie, u8 mask, f32 X/Y
in tiles, i32 outfit, i16 health and u8 walk type. Read mask 8 for i16 state bits, 64
for i8 floor, 2 for i16 target, time since seeing flesh and target angle. Always read
f32 direction in radians. Mask 4 adds i16 speed modifier, u8 prediction, f32 actual X/Y
and i8 Z. Mask 1 adds u8 state, 32 adds i16 body ID and u8 type 4. Mask 16 adds u8 path
goal (0 none, 1 with i16 player, 2 or 3 with f32 XYZ). Mask 128 adds i16 grappler and
UTF grapple type. An i32 skin texture index ends each entry. Health, time and speed
scaling remain UNVERIFIED.

The reference codec limits each list to 4096 entries.

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieSimulationUnreliable` and
`ZombieSimulationUnreliablePacket`, with ZombieSimulationPacket, ZombiePacket,
ObjectIDShort, PFBData and PathFindBehavior2.Goal. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
