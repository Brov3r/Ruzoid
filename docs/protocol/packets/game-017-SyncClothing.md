# SyncClothing

[Packet index](README.md#two-player-observations) · Game ID 17 · `86 00 11` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 383 | 1 | RO-0 | 1876 | 1876 |
| M | Server | 33 | 307–1216 | 14 | RO-0 | 1376 | 7096 |
| N | Client | 6 | 310 | 1 | RO-0 | 10124 | 30242 |
| N | Server | 22 | 310–540 | 6 | RO-0 | 10126 | 30247 |

Reference: `PacketTypes.PacketType.SyncClothing` and `SyncClothingPacket`. Observed sizes are samples, not protocol limits.

## Worn item list

`SyncClothingPacket` sends a ConnectionPlayer i16 and u8 item count.
The [actor convention](game-016-HumanVisual.md) applies in both directions.
N10124 and N10126 carry five items in 310 bytes. N10140 carries six
in 400 bytes. N14533 carries eight in 540 bytes. The larger M records
contain more entries with the same layout.

Each entry starts with an i32 item instance ID, two UTF strings for item
type and body location, then i32 texture choice and base texture, followed
by four finite normalized f32 tint components in RGBA order. UTF strings
use a nonnegative big-endian i16 byte count. The trailing patch count is
a single zero byte in every observed entry. There is no separate byte
length for a garment. Ruzoid bounds lists at 32 entries and validates
texture indices and colors before making the list available.

Worn IDs require an inventory lookup. A requested type or body location
alone cannot authorize ownership. [SyncVisuals](game-018-SyncVisuals.md)
carries surface details separately.

## Relationship to timed actions

`SyncClothingPacket.processServer` reconciles the complete list with
current worn slots. It can remove omitted garments, preserves server
bandage and wound entries, and looks up additions in existing inventory.
It then rebuilds and distributes the resulting list. The client can
construct a rendering copy for a missing remote item. This gives the
server no authority to create inventory from a type string.

M1876/M1880 shows a client update and matching reply before any timed
action in that run. Six N client messages repeat the same five-item
list. N10124 follows the previous timed completion N9919 by 2570 ms.
N10126 reproduces its garment fields. ID 17 can be handled independently
of ID 122. Before changing the list, check the owning player's instance
IDs, canonical types, locations, duplicates and incompatible slots.
Use authoritative item fields for the resulting broadcast.

**UNVERIFIED** — a changed client list following a successful wear or
unequip action, nonempty tailoring patches and modded locations.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
