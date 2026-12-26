# ObjectChange

[Packet index](README.md#two-player-observations) · Game ID 200 · `86 00 c8` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 77 | 11–81 | 9 | RO-0 | 486 | 7266 |
| N | Server | 22 | 7–64 | 3 | RO-0 | 24364 | 47658 |

Reference: `PacketTypes.PacketType.ObjectChange` and `ObjectChangePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Apply a named change to a world object. A discriminator selects a player, vehicle, dropped item, static moving object or square object locator. The selected object's change handler interprets the rest.

**UNVERIFIED** — Change-specific argument layouts, target lifetimes and dependencies.

## Build 42.23.0 reference layout

Server to client. A byte chooses a player (1, i16 ID), vehicle (2, i16 ID), loose item (3), corpse (4) or square object (0). The latter three take f32 tile X, Y and Z and an i32 item ID, static moving index or object index respectively. The next byte is IsoObjectChange. The base IsoObject.saveChange forms supported are 4 f32 container temperature, 5 UTF name, 7 boolean external water and 9 i32 sprite ID with a UTF name when nonzero. The client resolves the target before applying the change.

Source: `PacketTypes.PacketType.ObjectChange` and `ObjectChangePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Wooden barricade state

After a plank is added or removed on an existing barricade, the server
sends the current slot health on reliable ordered channel 0.
`ObjectChangePacket.write`, `Position.write`, `IsoObjectChange.STATE`
and `IsoBarricade.saveChange/loadChange` define the 33-byte form.
After the envelope come target type 0, three f32 tile coordinates,
an i32 index in the current square, change ordinal 10, four i16 plank
health values, then zero i16 sheet and bar health. The client updates
the sprite and lighting. The change carries no class or direction.
It requires the previously introduced [barricade](game-129-AddItemToMap.md#plank-barricade)
at that index. Channel 0 has no ordering guarantee relative to channel 1.

`IsoBarricade.addPlank` fills the first empty slot. Intact planks receive
1000, 1000, 1100, 1140, 1180, 1220, 1260, 1300, 1340, 1400 or 1500 HP
at Woodwork levels 0 through 10 per `IsoGameCharacter.getBarricadeStrengthMod`.
`ISUnbarricadeAction` and `IsoBarricade.removePlank` return one new plank
from the last occupied slot, capped at full condition, without returning nails.
For the last plank use [132](game-132-RemoveItemFromSquare.md#removing-construction).
**UNVERIFIED** on stock traffic for this change and its cross-channel timing.
