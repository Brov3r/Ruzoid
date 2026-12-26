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

**UNVERIFIED** — Damage calculation, cancellation and target-bearing variants on the live Ruzoid path.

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

## Solo shove miss

The Build 42.23.0 client sent three 94-byte reports to Ruzoid in the
solo game-actions run. Each followed [173](game-173-AttackCollisionCheckPacket.md#solo-shove-check).
After the marker and ID, all fields up to the square were identical.
The [fixture test](../../../crates/protocol/tests/empty_shove.rs) uses
the first report with a relocated square. Offsets include the envelope.

| Offset | Fields | Meaning |
| ---: | --- | --- |
| 3 | i16 0, i32 -2, u8 1 | Primary local slot, bare hands assigned by [7](game-007-ConnectedPlayer.md), one strike |
| 10 | i32 153 | [Square](game-153-PlayerHitSquare.md), no target object |
| 14 | i16 0, u8 1, i16 0, three empty UTF strings | Wielder online ID, player kind, no character flags or reactions |
| 25 | i16 2, f32 0, f32 0, f32 0.8 | Shoving, no charge, zero aiming value, observed combat speed |
| 39 | u8 8, u8 9 | AttackType.MISS, bare hands and shove bits set in AttackVars |
| 41 | u8 0, i16 0, f32 0, i32 0 | No ground target, no charge delta or recoil delay |
| 52 | three u8 zeros, i32 -2 | No standing, prone or final candidates, same bare hands |
| 59 | u8 1, 21 zero bytes, u8 0 | One Hit with zero force, direction, flags and damage, no tracers |
| 82 | f32 X, Y, Z | Integral attack square in tiles and floor number |

`CombatManager.addTargetHitObject` constructs a zero Hit for a null
target. `PlayerHitPacket.getPacketType` selects 153 in that case.
`CharacterID.set` carries the online ID even when the outer
`ConnectionPlayer` uses a local slot. `Player.Flags`, `AttackType` and
`AttackVars.AttackFlags` distinguish this miss from a stomp, grapple
or hit on an entity. `PlayerHitPacket.processServer` describes a
reconstructed reply to relevant clients, where the outer slot becomes
the online ID and `processClient` dispatches each nested strike.

Ruzoid accepts only this client shape after admission and rate checks,
with current wielder and bare-hands IDs, an empty primary hand and a
same-floor square within the connection's relevance distance. The
client held a rag in the secondary hand throughout these reports. The
distance limit follows `AntiCheatHitLongDistance.validate` (8 tiles
per relevant chunk times 1.2). This is a report check, never a reach
test for damaging a target. It makes no world change and sends no
response. The [shove sound](game-177-PlaySound.md#solo-shove-cue)
has its own route. **UNVERIFIED** — the other three 182-byte reports
recorded by size only, replay to other clients and any damage path.
The [other layout tests](../../../crates/protocol/tests/reference_simulation.rs)
are synthetic.
