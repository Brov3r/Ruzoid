# AddInventoryItemToContainer

## Removed dressing

On [self-removal](game-122-NetTimedAction.md#removing-a-rag),
`ISApplyBandage.complete` creates an instance of the stored dressing type
and calls the container addition writer. Ruzoid uses one ordinary group
of one fresh `Base.RippedSheets` item in the owner's primary inventory.
The item ID is reserved by the same transaction as the character change.
The action cannot specify an output type or destination. The exact stock
response to this action remains **UNVERIFIED**.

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

## Stationary object contents

The N7794 fixture carries kind 4, one group of one instance and a 120-byte
item record. Its square and both indices match the
[deposit request](game-120-ItemTransaction.md#object-containers).
The container key occupies 14 bytes, including the kind.

In the Build 42.23.0 source, `RequestItemsForContainerPacket.processServer`
sends the resulting list even when the initial fill produced no items.
`AddInventoryItemToContainerPacket.write` uses `CompressIdenticalItems.save`,
which writes an i16 zero count for the empty list. The corresponding
reader consumes that count and no group bytes. Ruzoid accepts this
19-byte empty form only for kind 4. It represents zero additions.

`processClient` sets the explored flag inside the new-item branch. An
empty addition neither marks the container explored nor clears existing
contents. The [requesting UI](game-134-RequestItemsForContainer.md#stationary-object-contents)
can already have marked it explored locally. A complete replacement
of previously known contents cannot be inferred from this message.
**UNVERIFIED** — empty kind-4 replies on the wire and the behavior of
an observer that did not request the contents.

## Server-generated clothing

The server can populate a container with an unequipped item from its own
dictionary. The generator takes a reserved instance ID and short type key.
It uses the [pristine garment writer](game-005-CreatePlayer.md) or the
[empty schoolbag record](#owned-schoolbags), then exposes the same item
for grouping on ID 125. No character, editor request or extra equipment
entry is created.

Ruzoid chooses neutral white tint and zero hue for garments. The belt uses
base texture 0 as in A672. Other garments leave the two texture indices
unspecified. `ItemVisual.save` omits each index whose value is −1.
The [loot tests](../../../crates/protocol/tests/loot.rs) compare the belt
with the sanitized A672 group after substituting its identity and tint.
This tests item serialization only. Loot distribution and rendering of
these variants in the stock client remain **UNVERIFIED**.

## Plain household items

The Build 42.23.0 `generated/items/normal.txt` definitions and `ItemKey`
identify these ten nonwearable items. They have no fluid component or
food, weapon or drainable payload. Ruzoid assigns the following local
dictionary indices after the schoolbag. They are independent of instance
IDs and of any official server's dictionary.

| Index | Short type | Unequipped weight |
| ---: | --- | ---: |
| 44 | Comb | 0.2 |
| 45 | Toothbrush | 0.2 |
| 46 | Toothpaste | 0.3 |
| 47 | Mirror | 1.0 |
| 48 | Razor | 0.2 |
| 49 | Sponge | 0.1 |
| 50 | BottleOpener | 0.2 |
| 51 | Corkscrew | 0.2 |
| 52 | Spatula | 0.6 |
| 53 | TinOpener | 0.6 |

`Item.InstanceItem` creates a `ComboItem`, which inherits
`InventoryItem.save` without appending subtype fields. The supported
pristine form has one use, maximum condition, default weight, no
`ItemVisual` and no entity components. The script's default wet cooldown
is zero. `InventoryItem.initialiseItem` marks the item initialized.
The resulting 16-byte record uses the seven-byte identity above, flag
byte 40 hex for an extension, i32 mask 02002000 hex for initialization
and wet cooldown, then f32 zero. This uses the same item boundary for
[hand state](game-019-Equip.md), [placement](game-129-AddItemToMap.md)
and nested single-instance groups.

The dictionary supplies the type because no visual carries a type string.
The editor and worn indices cannot assign a body slot to these items.
The [synthetic tests](../../../crates/protocol/tests/household.rs) do not
count as captured evidence. **UNVERIFIED** — these exact records on the
wire, client rendering, altered condition, custom fields and item use.

## Catalog materials and supplies

The Build 42.23.0 client resolves a plain item's signed short in the
[world dictionary](game-043-RequestData.md). For example, Ruzoid assigns
3407 to `Base.Paperclip` and 3780 to `Base.Rope`. Each uses the 16-byte
record [above](#plain-household-items). Only the two-byte dictionary
index and four-byte instance ID vary. The single group identifies one
actual object, even for scripts specifying a default spawn count.
The owner's [transfer](game-120-ItemTransaction.md), hand state, nested
bag and floor record retain this identity. No visual or worn index
accompanies the object.

Evidence comes from the client script `generated/items/normal.txt`,
`Item.InstanceItem`, `ComboItem`, `InventoryItem.initialiseItem` and
`InventoryItem.save/load`. A script with `ItemType = base:normal` can
still need additional fields. Creation callbacks, model choices,
components, non-default colors, capacity and wet state are outside this
subset. The server checks its reviewed catalog before constructing or
restoring a record. No client-supplied type, weight or state is trusted.
Bag checks use thousandths of an unequipped weight unit, so a 0.01
paperclip consumes space even when a bag is almost full.

**UNVERIFIED** — these additional records in a live client, their use in
recipes and any changes to their pristine state. Source-derived checks
do not add packet capture coverage.

## Craft results

After a committed [handcraft action](game-122-NetTimedAction.md#one-input-handcraft-requests)
the actor receives a kind-7 addition with its i16 OnlineID. Each output
is a single-instance group with its own positive ID and a pristine
catalog record. Ruzoid batches at most 12 groups per message. The client
adds them to the primary inventory. The [input removal](game-126-RemoveInventoryItemFromContainer.md#craft-input)
follows all additions. T4909 shows the ordering with separate additions
for a different recipe. The returning solo client displayed Rag (2)
after Rip Clothing and transferred one result in both directions.
**UNVERIFIED** — live grouped replies for the other recipes.

## Paired transfers

For a [pair](game-120-ItemTransaction.md#two-rags-in-one-transaction),
`Transaction.updateItem` sends one addition per instance, after that
instance's removal. Kind 7 goes privately to the actor on withdrawal.
Kind 4 goes to the actor and eligible observers on deposit. Each packet
contains one group of one instance. Both writes must have committed
before the first delivery. The solo client saw both rags enter the cupboard
and return to inventory. **UNVERIFIED** — a second viewer's live display.

## Carried crates

The same single-item path as [cardboard boxes](#carried-cardboard-boxes)
supports the following pristine, empty crates. `IsoWorld.getSpriteID`
maps the first tile-definition file's sheets and indices to the IDs below.
`ISMoveableSpriteProps.instanceItem` selects a dynamic item because the
verified base sprites have no custom item, grid, actor tool or light.
`InventoryItemFactory.createItemInternal` resolves that path through
`Moveables.Moveable`. `Moveable.ReadFromWorldSprite` combines any group
name with the custom name and divides the raw pickup weight by ten.

| Sprite ID | World sprite | Name | Weight |
| ---: | --- | --- | ---: |
| 5136, 5139 | `carpentry_01_16`, `carpentry_01_19` | Crate | 7.5 |
| 54307 | `location_shop_greenes_01_35` | Small Crate | 2.0 |
| 193536, 193537, 193544, 193545 | `location_military_generic_01_0`, `_1`, `_8`, `_9` | Military Crate | 7.5 |
| 95260–95263 | `furniture_storage_02_28` through `_31` | Small Chest | 3.0 |

Both strings use big-endian i16 byte lengths. The zero wet cooldown and
zero light flag remain unchanged. The server requires the complete record
to match one recognized sprite, including the name and weight. Pickup
and replacement still require the same unique source and empty contents.
The [placement fields](game-129-AddItemToMap.md#placing-a-crate) differ by material.
**UNVERIFIED** on the wire. V600 and V1158 exercised cardboard requests
and W978 requested a south-facing small chest. Neither establishes the
carried server reply. The dynamic sprite path is distinct from directly
spawning a `Mov_SmallChest` item.

## Carried cardboard boxes

On the single-tile [furniture pickup](game-122-NetTimedAction.md) path,
`ISMoveableSpriteProps.pickUpMoveableInternal` adds a new item to the
actor's root inventory and sends ID 125 before [removal](game-132-RemoveItemFromSquare.md).
The actor receives a kind-7 inventory address with the i16 OnlineID,
one group of one instance, and a length-prefixed item. The complete
envelope for the subset below is 71 bytes. The client resolves the type
from its world dictionary and reads the sprite when loading the item.

Build 42.23.0 tile definitions give sprites 95248 through 95251 the keys
`furniture_storage_02_16` through `furniture_storage_02_19`, pickup weight
20 tenths, name `Cartbox` and no custom item, grid or light. The Lua
factory passes a dynamic sprite name under `Moveables`. The item factory
resolves the generic script via `ScriptManager.FindItem`. The script is
`Base.Moveable` in `generated/items/moveable.txt`. Ruzoid assigns it
dictionary ID 54 after household loot. `Base.Mov_CardboardBox` instead
refers to `trashcontainers_01_24`, a different box.

For a pristine, empty box, `Item.InstanceItem`, `InventoryItem.save`
and `Moveable.ReadFromWorldSprite`, `save` and `load` imply this 55-byte
version-253 record. Offsets exclude the i32 length.

| Offset | Type | Field |
| ---: | --- | --- |
| 0 | i16, u8, i32 | Dictionary ID, FF marker and new positive item ID |
| 7 | u8, u32 | 0x40, then 0x02002088 for initialized state, name, custom weight and wet cooldown |
| 12 | UTF | Seven-byte name `Cartbox` with i16 length |
| 21 | f32, f32 | Weight 2.0 and zero wet cooldown |
| 29 | UTF | 23-byte world sprite key with i16 length |
| 54 | u8 | Zero, no light data |

This same record persists in a character inventory. It has no item visual
or nested contents. Ruzoid restricts these items to the inventory root,
excluding the editor, clothing, hands and bags. [Placement consumes the ID](game-126-RemoveInventoryItemFromContainer.md#placing-a-carried-box).
**UNVERIFIED** — exact live bytes and client behavior for these boxes.
The [source-derived tests](../../../crates/protocol/tests/cartons.rs)
do not contribute to capture coverage.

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

## Trade settlement

After [settlement](game-266-TradingUIUpdateState.md) the server sends one private
inventory update per received instance to the affected owner. The container is
the owner's root inventory identified by online ID. Removals precede additions
on reliable ordered channel 1. Instance IDs survive the transfer. Evidence
comes from `TradingManager.update`. A live exchange is **UNVERIFIED**.

## Vehicle cargo

On a committed [deposit](game-120-ItemTransaction.md#carnormal-cargo),
the server sends ID 125 to relevant vehicle viewers after the private
inventory removal. `ContainerID.write` emits kind 6, vehicle-square X
and Y (i32 tiles), signed floor byte, i16 vehicle ID and i16 part
index. An i16 count of one at offset 17 starts a standard
[version-253 group](#version-253-item-groups) with i32 multiplicity 1
and the authoritative sized item. Several independent additions may
use one group per item.

`AddInventoryItemToContainerPacket.processClient` requires the vehicle
and its part to be registered. It adds previously absent IDs, marks
the container explored and refreshes the part's capacity weight. A
duplicate ID is an error. This message does not replace existing
contents. Its ordered channel 1 cannot order delivery against a
channel 0 [full vehicle](game-069-VehicleFullUpdate.md#cargo).
Use the save for first introduction. Retrieval uses the ordinary
private root addition instead. **UNVERIFIED** — a capture of kind 6
additions. The encoder uses the shared writer and observed item groups.

## Pristine construction tools

Version 253 uses `HandWeapon` for the plank as well as four tools.
The inventory change carries a normal length-prefixed item with a
seven-byte registry and instance header. Only server-created, full
condition items are projected. IDs in the table illustrate the current
catalog snapshot. The loader looks them up by script name, validates
the field profile, then uses the resulting dictionary on every save.

| Short name | ID | Weight | Condition | Max range | Min damage | Max damage | Min angle |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Crowbar | 1300 | 2 | 15 | 1.25 | 0.6 | 1.15 | 0.75 |
| Hammer | 1914 | 1.5 | 10 | 1.1 | 0.5 | 1 | 0.67 |
| Plank | 3542 | 3 | 10 | 1.3 | 0.4 | 0.6 | 0.75 |
| Sledgehammer | 4131 | 6 | 10 | 1.35 | 2 | 3 | 0.8 |
| Sledgehammer2 | 4132 | 6 | 10 | 1.35 | 2 | 3 | 0.8 |

`Item.InstanceItem`, `InventoryItem.save/load` and `HandWeapon.save/load`
establish the common and weapon sections. Byte 0x40 selects a u32 mask.
Bits 13 and 25 select f32 wet cooldown zero and initialized status.
Hammers also set bit 26. The optional entity body contains two components.
`GameEntity.saveEntity` gives each an i32 length including its i16
component ID but excluding the length word. Component 1 uses the 8-bit
attribute index form, u16 count two, then index 1 and i32 head condition
10, index 4 and i32 repair count zero. Component 9 has two true bytes
for an item with a script name, then the full UTF name. See
`Item.DoParam`, `GameEntityFactory.CreateInventoryItemEntity`,
`AttributeContainer`, `Attribute`, `AttributeInstance.Int` and `EntityScriptInfo`.

The weapon u32 mask 0x01800219 selects the four table floats in order
followed by f32 minimum and maximum sight ranges, both zero for these
scripts. The plank uses 0x01800211 because minimum damage equals the
0.4 default. Melee minimum range differs from ranged minimum range.
It does not set bit 1. No ammo, attachments, model override or blood
fields are present. The receiver constructs the item by registry ID
and reads each selected field before inserting it in the container.

**UNVERIFIED** on stock traffic for these five saves, including the
ordering of components in a client re-save. Ruzoid accepts only the
canonical server projection. No client weapon statistics are imported.
