# PlayerHitSquare

[Packet index](README.md) | Game ID 153 | Nested strike

## Build 42.23.0 reference layout

Nested in either direction of [PlayerHit](game-152-PlayerHit.md). After the [shared player, weapon, hit list and tracer list](game-152-PlayerHit.md#shared-fields), the following target ends the strike. The target is a square (three f32 coordinates X, Y, Z in tiles). A swing with no object target uses this branch.

Source: `PacketTypes.PacketType.PlayerHitSquare` and `PlayerHitSquarePacket` (write and parse).

The [solo shove miss](game-152-PlayerHit.md#solo-shove-miss) confirms one
153 nested in each 94-byte client envelope. `Square.set` reads the
wielder's attack square and `Square.process` resolves that position for
the receiving character. `PlayerHitSquarePacket.getTarget` returns no
object. Ruzoid validates the coordinates without setting an attack
target, changing a tile or registering a separate network ID.
**UNVERIFIED** — observer playback and support for other square variants.
