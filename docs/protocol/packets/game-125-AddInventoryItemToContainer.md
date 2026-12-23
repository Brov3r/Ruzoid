# AddInventoryItemToContainer

[Packet index](README.md#two-player-observations) · Game ID 125 · `86 00 7d` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 53 | 43–1568 | 49 | RO-1 | 10557 | 10683 |
| N | Server | 16 | 35–985 | 13 | RO-1 | 7794 | 39511 |
| T | Server | 372 | 43–1867 | 246 | RO-1 | 699 | 7813 |
| U | Server | 229 | 36–1510 | 183 | RO-1 | 1997 | 4007 |

Reference: `PacketTypes.PacketType.AddInventoryItemToContainer` and `AddInventoryItemToContainerPacket`. Observed sizes are samples, not protocol limits.

## Version-253 item groups

After a [ContainerID](game-120-ItemTransaction.md), `CompressIdenticalItems`
writes an i16 group count. Each group has an i32 instance count and
one item prefixed by its i32 byte length. Additional instances supply
their own i32 IDs after the item. N9649 and N9906 add one inventory
item. N7794 targets an object. N30289 contains seven individual groups
for a dead body. M10559 includes a two-instance group.

The `InventoryItem.save` header is an i16 dictionary index, marker
minus one and i32 instance ID. Ruzoid checks those fields, group
counts, length boundaries and the additional ID. The rest of each
item is a bounded opaque version-253 record. It requires the corresponding
game definition to interpret it. No client item body is accepted on this ID.

## Receiving additions

The server sends a new inventory entry to its owner or a world-container
change to nearby clients. `AddInventoryItemToContainerPacket.processClient`
resolves the target, skips duplicate IDs, marks the container explored
after an addition and updates queued action references. A repeated bag
in a corpse can refresh the existing bag's contents. M10577 contains a
single pair. M10559, M10585, M10676 and M10678 mix pairs and individual
groups. Every member has a distinct identity. The group count and
instance count do not describe the remaining uses of an item.

In [T699](game-120-ItemTransaction.md#floor-to-inventory) the primary
inventory receives the same dictionary and instance IDs as T640.
The 100-byte records differ only at zero-based offsets 96 and 97.
The specific cause is **UNVERIFIED**. The framing tests replace private
item data and make no claim of byte-identical dynamic state.

## Version-253 item state

The following details come from the save and load methods of
`InventoryItem`, `Clothing`, `HandWeapon`, `InventoryContainer` and
`ItemContainer`. They explain why ordinary framing cannot authorize
editing an item. Variant-specific byte layouts outside the captured
subset remain **UNVERIFIED** on the wire.

* The dictionary key selects a type in this world. The instance ID
  identifies one particular item. After the seven-byte header, one
  flag byte controls optional i32 remaining uses (bit 0, default 1),
  custom color (bit 1), a condition byte (bit 2, default maximum),
  visual data (bit 3), packed RGBA (bit 4), f32 capacity (bit 5) and
  an extended i32 mask (bit 6). Extended state can include mod data,
  repairs, custom weight, ammunition, attachments and entity components.
* Clothing appends a separate mask for sprite, dirt, blood, wetness,
  last wetness update and patches. These are distinct from the player's
  [list of worn instances](game-017-SyncClothing.md).
* Weapons append a different i32 mask for range, damage, firing and
  reload parameters, attachments, magazine, chamber and jam state.
  Their per-instance data depends on the selected type.
* Bags append an i32 container ID, i32 weight reduction and an embedded
  container. Container state holds a type string, explored flag, another
  grouped item list, looted flag and i32 capacity. A bag move therefore
  requires ownership checks covering all descendants. A destination inside
  the moved bag creates a cycle. `Transaction.updateItem` checks the
  destination's chain of containing items.

## Carried bag

T2350 gives the actor one schoolbag via a 629-byte message. Its 613-byte
item record includes the following suffix, with offsets relative to the
dictionary key. The base item has variable-length visual and mod data.
These offsets apply only to this sample.

| Offset | Type | Field |
| ---: | --- | --- |
| 117 | i32 | Internal container ID, −1 here |
| 121 | i32 | Weight reduction, 70 here |
| 125 | UTF | Container type with 13 bytes of text |
| 140 | boolean | Explored flag, true |
| 141 | i16 | Two item groups |
| 143, 245 | i32, i32, bytes | One instance per group and 94 or 355 bytes of saved state |
| 608 | boolean | Looted flag, false |
| 609 | i32 | Capacity, 15 here |

T3768 targets [kind 8](game-120-ItemTransaction.md#carried-containers)
and uses a single group with a 224-byte child record. The 244-byte message
contains the actor and bag item ID before the group count. T3855 sends
the identical child record back to the root inventory. The original second
child from T2350 appears in T3903 with the same instance ID and 12 more
bytes. The extended mask adds bit 30, corresponding to three f32 world
rotation fields in `InventoryItem.save`. T3968 returns that 367-byte
record unchanged.

T2508 also has a 139-byte object-container message with group sizes 11,
1 and 1. Its first group carries ten additional IDs. The current grouped
codec accepts at most two instances per group. T2551 includes a type 0
target whose purpose is **UNVERIFIED**. General item-state decoding,
arbitrary repetition counts and other container types remain **UNVERIFIED**.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)

## Bags on the ground

For a [direct deposit](game-120-ItemTransaction.md#bags-on-the-ground),
`Transaction.updateItem` sends the addition to relevant connections.
`AddInventoryItemToContainerPacket.setData` and `write` put the kind-2
endpoint (square and bag item ID) before the compressed items. A single
child uses i16 group count 1, i32 quantity 1 and a size-prefixed version-253
record. `ContainerID.findObject` resolves the bag on that tile and
`processClient` adds the child to its contents. This notification carries
no private player inventory. The reverse route uses the usual private
kind-7 addition. **UNVERIFIED** in captures for a bag on the ground.

## Owned schoolbags

Ruzoid's canonical instance is a server-selected subset of the Build 42.23.0
save format. It differs from T2350's generated loot and mod data. The sources
are `InventoryItem.save`, `ItemVisual.save`, `InventoryContainer.save`,
`ItemContainer.save`, `InventoryItem.getUnequippedWeight` and
`ItemContainer.getContentsWeight`. The shipped container definition and
`Bag_SchoolBag` clothing metadata supply the bag defaults. No game files are
read at runtime.

* i16 dictionary ID, byte ff, positive i32 instance ID and byte 48 hex
  for visual data and an extension mask.
* ItemVisual flags 0d hex select tint, alternate texture and hue. Three UTF
  fields contain `Base.Bag_Schoolbag`, an empty alternate model and
  `Bag_SchoolBag`. White RGB, texture choice 0 (black), f32 hue zero and six
  empty body-part arrays finish the visual. The body slot is `base:back`.
* The i32 extension mask 02000000 hex marks initialization. The next fields
  are i32 internal ID −1, i32 weight reduction 70, UTF `Bag_Schoolbag` and
  explored byte 1.
* An i16 count precedes single-instance groups. Each group consists of i32
  multiplicity 1, i32 record size and that many bytes of another validated
  inventory item. Looted byte 0 and i32 capacity 15 finish the bag.

The limits are 4096 bytes per complete record, 32 items across the whole
inventory, two bag levels and a 32 KiB character. Capacity uses the sum of
unequipped weights, including nested contents. Weight reduction never changes
the space available inside a bag. The bag weighs 1.0 empty. The starter
weights use the Build 42.23.0 item scripts and the `Item` default of 1.0.
Server-side weights are represented in tenths of a unit.

The [synthetic examples](../../../crates/protocol/tests/owned_bags.rs) cover
this canonical subset. One unmodified 42.23.0 client picked up and wore
an empty schoolbag placed on the floor in the isolated test world. The server
then recorded a hat moving from the floor into the bag and back to the root
inventory. Restoring a nonempty bag on reconnect and moving a bag inside
another bag remain **UNVERIFIED** on the real client.

A direct deposit from another bag or a loose object uses the same private
kind-8 destination and single group as T3760-3768. The source removal
precedes the addition. See [direct deposits](game-120-ItemTransaction.md#direct-deposits-and-rejection).
These combinations are **UNVERIFIED** in captures.
