# PlayerDeath

[Packet index](README.md#two-player-observations) · Game ID 22 · `86 00 16` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 1317–2601 | 2 | RO-0 | 2943 | 7176 |

Reference: `PacketTypes.PacketType.PlayerDeath` and `DeadPlayerPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Announce death and place a body in the world. DeadCharacterPacket combines a position, object identity, victim and killer references, a float angle, a front-fall flag, reanimation time and a short index. The player variant also carries character data. The receiver reconciles the dead survivor and its corpse. M later shows [replacement admission](game-008-ConnectCoop.md).

**UNVERIFIED** — Nested clothing, inventory, corpse state and alternative causes of death.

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

Build 42.23.0 sources include `PacketTypes.PacketType.PlayerDeath` and
`DeadPlayerPacket`, with DeadCharacterPacket, CharacterID, ObjectIDShort,
IsoDeadBody.writeInventory, ItemContainer.save and IsoGameCharacter.readInventory. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
