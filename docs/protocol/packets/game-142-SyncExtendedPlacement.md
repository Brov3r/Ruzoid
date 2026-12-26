# SyncExtendedPlacement

[Packet index](README.md#game-packets) · Game ID 142 · `86 00 8e` · **Both directions**

## Source-derived layout

The client requests a placement adjustment. The server resolves the item and distributes changes
nearby. The recipient updates the world item's placement.

Fields after the three-byte envelope are big-endian.

Square coordinates, i32 item ID, three f32 offsets X, Y, Z within the tile and three f32
rotations around those axes in degrees. The supported ranges are 0–1 and 0–360 respectively.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncExtendedPlacement`,
`SyncExtendedPlacementPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Persisted loose supply placement

`SyncExtendedPlacementPacket.setData` takes the tile, instance ID and
three offsets from the loose world object. Its three angles come from
the contained item. The receiver finds the exact ID among world items
on that square. The stock parser clamps inputs to the ranges above.
Ruzoid rejects non-finite and out-of-range values before lookup.
`updateObject` sets the offsets and item rotations. It does not change
the object's extended-placement flag, replace a container or move the
item to a different square. The relay uses Reliable delivery and excludes
the sender.

`InventoryItem.save/load` stores the XYZ rotation triplet in degrees
after the ordinary item fields. Secondary bit 30 selects three f32
values in version 253. Ruzoid accepts this extension only on the ten
household items and 543 registered pristine supplies. The initialized
header becomes `40 42 00 20 00` and is followed by the zero wet cooldown
and twelve rotation bytes. The rotation travels with that item through
individual transfers, including pickup and another drop. Offsets belong
to the current [floor insertion](game-129-AddItemToMap.md), so a fresh
drop uses its own initial offsets and time.

The tick requires a confirmed generation, introduction of this instance,
current reach and a free inventory, item and tile. Equal placements do
not start another decision. A changed placement receives one cancellable
decision before the conditional SQLite update. The index, instance ID,
registry, square and drop time are preserved. Only after success does
the tick update the cached insertion and notify other nearby viewers.
On cancellation or known failure the sender gets the previous placement
when all three prior angles were explicit. A freshly dropped item has
no stored rotation triplet. Its default Z sentinel −1 cannot be sent
in a 142, so the first rejected edit has no invented correction.

**UNVERIFIED** on the wire, including stock rendering and the UI after
a first rejected adjustment. Mixed saves with other optional fields,
rotated stacks and grouped transfers are outside this subset.

## Physical access

The tick checks intervening edges before authorizing a change to a loose item.
A blocked target cannot be modified. The [access rules](game-134-RequestItemsForContainer.md#physical-access)
use the last approved position. The wire layout is unchanged. Live
client feedback when access is blocked is **UNVERIFIED**.
