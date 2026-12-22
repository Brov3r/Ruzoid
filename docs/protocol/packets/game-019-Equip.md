# Equip

[Packet index](README.md#two-player-observations) · Game ID 19 · `86 00 13` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 36 | 13 | 1 | RO-0 | 1908 | 15434 |
| M | Server | 38 | 7 | 1 | RO-0 | 3178 | 15438 |
| N | Client | 8 | 13 | 1 | RO-0 | 558 | 44277 |
| N | Server | 17 | 7–289 | 3 | RO-0 | 562 | 44282 |

Reference: `PacketTypes.PacketType.Equip` and `EquipPacket`. Observed sizes are samples, not protocol limits.

## Hand state

Client messages contain a signed i16 primary slot and two signed i32
item instance IDs in primary and secondary order. Minus one is empty.
N558 clears both hands. N9681 and N9926 carry a primary ID and an empty
secondary hand. M1908 has an unassigned player field of minus one and
empty hands. It cannot authorize a change to an active player.

The server sends an i16 OnlineID followed by a byte status for each hand.
N562 and N5844 contain two zero statuses. A primary status of one adds
an i32 byte count, a [version-253 item](game-125-AddInventoryItemToContainer.md)
and an extra-visual boolean. That boolean is false in N9671 and N9918,
with 277-byte and 80-byte items respectively. The item bodies match those
introduced in N9649 and N9906. The secondary status is zero.
`EquipPacket` resolves submitted IDs against the sender's inventory.

**UNVERIFIED** — a second equipped item, a shared two-handed item and
the extra visual block.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
