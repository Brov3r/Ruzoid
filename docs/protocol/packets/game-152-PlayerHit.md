# PlayerHit

[Packet index](README.md#two-player-observations) · Game ID 152 · `86 00 98` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 6 | 260–275 | 3 | RO-0 | 1512 | 1876 |
| M | Server | 6 | 260–275 | 3 | RO-0 | 1517 | 1880 |
| N | Client | 12 | 94–276 | 7 | RO-0 | 9116 | 38012 |
| N | Server | 24 | 94–276 | 7 | RO-0 | 9117 | 38016 |

Reference: `PacketTypes.PacketType.PlayerHit` and `PlayerHitPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report a survivor's hit sequence. Player and weapon records precede a byte hit count. Each hit has an i32 type ordinal and a type-specific record. Resolution depends on the equipped weapon, target and attack state.

**UNVERIFIED** — Per-hit subtypes, damage calculation and cancellation.

## Build 42.23.0 reference layout

Both directions. A ConnectionPlayer i16 and weapon instance i32 precede a byte strike count (0 to 127). Each strike starts with its i32 ordinal 153 through 158, then the player record, weapon i32 matching the outer weapon, a byte count of hits and a byte count of tracers, each followed by its records. See the child pages for the final target. The server checks attacker, equipped weapon, target and range before forwarding valid strikes. Parsing alone cannot deal damage.

### Shared fields

The field writers are in `network.fields.hit`, `network.fields.character`,
`MovingObject` and `NetObject`. A ConnectionPlayer is a local slot from
the client and an online ID from the server. A MovingObject is a byte kind
(0 none, 1 object, 2 player, 3 zombie, 4 animal, 5 vehicle, 6 body, 7 moving)
and i16 ID or index. Kinds 1, 6 and 7 append i32 X and Y and i8 Z.
A NetObject is zero for absent or one plus i16 index, i32 X and Y and i8 Z.

Both hit characters start with i16 ID, byte character type, i16 flags and
three UTF reaction strings for character, player and zombie. A zombie (2)
adds i16 flags and UTF outcome and position. A player (1) adds i16 flags,
f32 charge, aiming and combat speed, byte AttackType, byte attack flags,
MovingObject ground target, f32 charge delta and i32 recoil delay. Standing,
prone and final hit candidates each use a byte count and HitInfo entries.
Each entry has a MovingObject, a NetObject window, f32 X, Y, Z, dot product,
squared distance and i32 chance. Candidate, hit and tracer lists allow at
most 100 entries each.

Hit contains f32 force and direction X and Y, one head byte, booleans for
legs, ignored damage, miss and knife removal, then f32 damage. Vehicle
damage adds three booleans for rear impact, stagger and knockdown. A fall
is f32 X, Y, Z and direction. Tracers start with endpoint and square
booleans and f32 range, then optional f32 X, Y, Z and optional i32 X, Y
and i8 Z respectively. Strike ordinals 153 through 158 have no independent
network dispatch. See their pages for the target after this common prefix.

Source: `PacketTypes.PacketType.PlayerHit` and `PlayerHitPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
