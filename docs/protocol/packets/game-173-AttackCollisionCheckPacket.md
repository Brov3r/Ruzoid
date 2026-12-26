# AttackCollisionCheckPacket

[Packet index](README.md#two-player-observations) · Game ID 173 · `86 00 ad` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 6 | 15 | 1 | RO-0 | 1511 | 1875 |
| N | Client | 12 | 15 | 1 | RO-0 | 9115 | 38011 |

Reference: `PacketTypes.PacketType.AttackCollisionCheckPacket` and `AttackCollisionCheckPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Check an attack collision. The wielder and weapon are followed by an i32 hit count and a short flags field. This check is separate from the hit sequence.

**UNVERIFIED** — Timing window and collision result.

## Build 42.23.0 reference layout

Client to server. ConnectionPlayer i16, weapon instance i32, proposed hit count i32 and i16 flags. The server checks the collision report against the equipped weapon and actor. The count is metadata with no following list.

Source: `PacketTypes.PacketType.AttackCollisionCheckPacket` and `AttackCollisionCheckPacket` (write and parse).

## Solo shove check

Six byte-identical 15-byte reports arrived from the stock 42.23.0
client in the solo game-actions run. The [fixture test](../../../crates/protocol/tests/empty_shove.rs)
checks the first. Offsets include the game envelope.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 0 | Local slot of the wielder |
| 5 | i32 -2 | Bare-hands instance assigned to this player by ID 7 |
| 9 | i32 0 | Empty hit candidate list at collision check |
| 13 | i16 2 | Bit 0 (aim at floor) clear, bit 1 (shove) set |

`CombatManager` sends this count before constructing the final hit
lists. The [94-byte miss](game-152-PlayerHit.md#solo-shove-miss) has one
zero Hit despite this zero count. The other three ID 152 lengths were
182 bytes. ID 173 alone proves neither a miss nor an impact.
`AttackCollisionCheckPacket.processServer` sets the action flags,
accounts for endurance and muscle strain and remembers the count.
It sends no direct reply. Neither message has a shared action reference.

Ruzoid validates only the captured primary-slot, zero-count shove with
the admitted player's bare-hands ID and free primary hand. Rate limits
and session ownership apply independently to the two reports. No
attack state, stamina, strain, XP or damage is changed. **UNVERIFIED** —
resource costs, other flag combinations and other equipped weapons.
