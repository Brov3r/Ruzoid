# ZombieDeath

[Packet index](README.md#two-player-observations) · Game ID 53 · `86 00 35` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 891 | 1 | RO-0 | 30244 | 30248 |

Reference: `PacketTypes.PacketType.ZombieDeath` and `DeadZombiePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Announce zombie death. The common DeadCharacterPacket prefix carries death location, corpse and character identifiers, fall orientation and reanimation fields as in [22](game-022-PlayerDeath.md). The zombie variant includes body data used to create its remains.

**UNVERIFIED** — Per-item corpse data and alternative death layouts.

## Reference layout

The server announces a death. The client reconciles the victim and creates the corpse
with the supplied inventory.

Three f32 tile coordinates, i16 corpse ID and u8 type 4, victim and killer each i16 ID
plus u8 character type (0 unknown, 1 player, 2 zombie, 3 animal), f32 angle, front-fall
boolean, f32 reanimation time and i16 body index. Time units are UNVERIFIED. The
inventory has UTF container type, explored boolean, i16 group count followed
by [compressed base items](game-300-SendItemListNet.md), looted boolean and
i32 capacity. Two byte counts introduce the worn and attached lists. Each
entry is a UTF location and an i16 index into the expanded item order.
The reader checks the index against the total without expanding the groups.
World-specific location names and additional item subclasses are UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieDeath` and
`DeadZombiePacket`, with DeadCharacterPacket, CharacterID, ObjectIDShort,
IsoDeadBody.writeInventory, ItemContainer.save and IsoGameCharacter.readInventory. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
