# UpdateOverlaySprite

[Packet index](README.md#two-player-observations) · Game ID 211 · `86 00 d3` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 49 | 1 | R | 10573 | 10577 |

Reference: `PacketTypes.PacketType.UpdateOverlaySprite` and `UpdateOverlaySpritePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Change a sprite overlay. An object reference and UTF overlay name precede four floats for RGBA. The existing world object supplies the base sprite.

M10573 and M10577 both use NetObject type 1, an i16 object index,
i32 X and Y, signed byte Z, then an i16-length UTF-8 name and four
f32 values equal to −1. The codec preserves this color tuple.

The installed client's `WorldFiller` and
`ContainerOverlays.updateContainerOverlaySprite` select the overlay
from the primary container's direct item count. Ruzoid uses the first
room-independent food style for industrial fridge tiles 22/40 (south)
and 23/41 (east) in `appliances_refrigeration_01`. One through six items
select `food_01_62` or `food_01_63`, seven or more select `food_01_54`
or `food_01_55`. The selection is server policy. Freezer slots are excluded.

`IsoObject.setOverlaySprite` and `UpdateOverlaySpritePacket.processClient`
use an empty name to clear the overlay. The receiving client updates the
referenced object in place without echoing the notification. Only a
successful authorized disclosure or a committed count change can publish
this appearance to an in-range viewer of that indexed object.

**UNVERIFIED** — explicit colors, vanilla style randomization, live removal
and rendering on these objects. The empty name is source-verified only.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
