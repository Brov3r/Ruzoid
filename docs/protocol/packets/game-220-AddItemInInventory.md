# AddItemInInventory

[Packet index](README.md#two-player-observations) · Game ID 220 · `86 00 dc` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 48–64 | 2 | R | 14329 | 43055 |

Reference: `PacketTypes.PacketType.AddItemInInventory` and `AddItemInInventoryPacket`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

The server grants items to one player. The client inserts them and resolves queued
action references. AddItemInInventoryPacket.write calls InventoryItem.save directly,
so the per-item length from [ID 125](game-125-AddInventoryItemToContainer.md) must
not be consumed here.

i16 recipient OnlineID, i16 addition count, then unframed version-253 item records.
Each record starts with i16 dictionary ID, byte ff, i32 instance ID and u8 save
flags. The reference codec supports single base records without subtype payloads.
InventoryItem.save supports flags 1 for i32 uses, 2 for custom color, 4 for one
condition byte, 8 for ItemVisual.save, 16 for four packed color channels when
custom color is set, 32 for f32 capacity and 64 for an i32 extension mask.

Each set extension bit contributes its field in ascending zero-based bit order.
Bits 1, 6, 14, 16 and 25 mark activation, custom naming, favorite, infection and
initialization without data. Other supported bits are listed below. Byte data,
embedded entities, animal tracks and unassigned bits are excluded.

| Bit | Value |
| ---: | --- |
| 0 | Kahlua table of custom item data |
| 2 | i16 repair count |
| 3 | UTF custom display name |
| 5 | i32 extra-item count and i16 dictionary IDs |
| 7 | f32 custom weight |
| 8 | i32 key ID |
| 10 | i32 remote control ID and i32 range |
| 11 | Three packed RGB bytes |
| 12 | UTF worker |
| 13 | f32 wet cooldown |
| 15 | UTF stash map |
| 17 | i32 ammunition count |
| 18 | i32 attached slot |
| 19 | UTF attached slot type |
| 20 | UTF attachment model |
| 21 | i32 maximum capacity |
| 22 | i16 recorded media index |
| 24 | f32 world scale |
| 28 | UTF texture name |
| 29 | i32 model index |
| 30 | Three f32 world rotations X, Y, Z |

Weight, cooldown, range and rotation units are UNVERIFIED.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.AddItemInInventory` and
AddItemInInventoryPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
