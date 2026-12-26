# Inventory identity and persistence

This note covers the [SQLite worker](../crates/server/src/profiles/inventory.rs)
and the [tick owner](../crates/server/src/udp/replication/items.rs). The
[server guide](SERVER.md#inventory-and-items-on-the-floor) describes the
playable subset. A storage operation alone does not establish client support.

## What identifies an item

The [world dictionary](../crates/server/src/registry.rs) gives each type a
stable index. Many instances can use the same type. Each individual item
has a positive instance ID unique within its world reset. A worn slot refers
to an index in the owner's ordered inventory. A floor object has an insertion
index local to its square. Both indices can change when a different item
leaves the list. Neither is a durable instance ID.

The [version-253 save](protocol/packets/game-005-CreatePlayer.md) stores
individual starter garments in single-instance groups. The server parses
each against its dictionary and checks the worn references. The owner can
change its worn state without copying the item into a second collection.
The [group format](protocol/packets/game-125-AddInventoryItemToContainer.md)
can also represent multiple identical items with distinct IDs. A repetition
count does not give the client permission to increase a quantity. A remaining
use count is a separate property of an instance.

The read-only Build 42.23.0 references `InventoryItem.save`,
`CompressIdenticalItems.save/load` and the overrides in `Clothing`,
`HandWeapon` and `InventoryContainer` explain why the dictionary and
instance record must travel together. Omitted values can depend on type
defaults. The base record can carry condition, remaining uses, repairs,
ammunition, visual data and modifiers. Clothing can add dirt, blood,
wetness and patches. Weapon overrides include attachment records and
chamber state. A bag can carry its own container identity, weight
reduction and serialized contents. **UNVERIFIED** for general persistence
and transfer in Ruzoid are damaged clothing, weapon defaults and
attachments, repeated groups in character saves, modifiers and nested
contents. [SyncItemFields](protocol/packets/game-149-SyncItemFields.md)
supplies no authority to replace any of those records.

## Catalog supplies

The [offline generator](../tools/catalog.py) examines the full declaration
before dropping script-only fields. A positive `plainWeightMilli` means
the item passed the reviewed ComboItem rules and has a positive weight
of at most 15 units with up to three decimal places. Components, unknown
fields, creation callbacks, variable models and non-default saved color
or wet state prevent eligibility. Build 42.23.0 has 543 such types after
the [original 55 entries](../crates/server/src/wardrobe.rs). Some earlier
household items also have this marker and keep their original definitions.

Startup loads these short keys, signed dictionary IDs and weights from
the embedded SQLite catalog. An ID has a single meaning across admission,
loot, held items, nested bags, furniture transactions and restart. The
server can issue 597 loot types including the original clothing, bag and
household items. The generic furniture script remains exclusive to
authorized pickup. None of the new supplies is available to the clothing
editor. In particular, dictionary membership alone cannot grant an axe,
food or drainable items. The [group record](protocol/packets/game-125-AddInventoryItemToContainer.md#catalog-materials-and-supplies)
contains no weight. Every enclosing schoolbag accounts for the complete
unequipped weight in thousandths, including a 0.01 paperclip.

The [catalog test](../crates/server/tests/unit/wardrobe.rs) checks every
approved item through the version-253 save and the actual server dictionary.
The [stationary sheet scenario](../crates/server/tests/unit/udp/replication/items/discovery.rs)
follows ID 3898 through a first roll, private disclosure, transfer to the
character, restart, return to storage and another startup scan.

## Inventory packet map

The groups below follow the Build 42.23.0 `PacketTypes.PacketType`
ordinals and the packet handlers named in that enum. Links point to
the [packet reference](protocol/packets/README.md) where a page exists.
This is a map of responsibilities. A handler in the reference game does
not imply a Ruzoid implementation. Wire forms without captured evidence
remain **UNVERIFIED**. The [registry](protocol/REGISTRY.md) tracks codec
and server support separately.

| Area | Related IDs and boundary |
| --- | --- |
| Private save and public presentation | [4](protocol/packets/game-004-LoadPlayerProfile.md) and [5](protocol/packets/game-005-CreatePlayer.md) restore or create a survivor. [7](protocol/packets/game-007-ConnectedPlayer.md) and [15](protocol/packets/game-015-PlayerDataRequest.md) concern introduction and refresh. [16](protocol/packets/game-016-HumanVisual.md), [17](protocol/packets/game-017-SyncClothing.md), [18](protocol/packets/game-018-SyncVisuals.md) and [19](protocol/packets/game-019-Equip.md) represent appearance, worn instances, layer conditions and hands. |
| Other equipment changes | 25 attaches items to character locations. 33 can drop or throw held items and trigger a hand update. 34 carries clothing wetness. Each differs from an ordinary inventory transfer. |
| Foraging and actions | 29–32 cover a found item, zone request, pool and spot. [120](protocol/packets/game-120-ItemTransaction.md) moves instances. [121](protocol/packets/game-121-GeneralAction.md) cancels actions. [122](protocol/packets/game-122-NetTimedAction.md) includes clothing, hand selection and a crafting request. 123 and 124 concern building and fishing. |
| Container membership | [125](protocol/packets/game-125-AddInventoryItemToContainer.md) adds, [126](protocol/packets/game-126-RemoveInventoryItemFromContainer.md) removes, 127 replaces and 128 uses the same removal handler family. [134](protocol/packets/game-134-RequestItemsForContainer.md) requests contents. 135 removes contested IDs recursively. |
| World objects | [129](protocol/packets/game-129-AddItemToMap.md) inserts a serialized object. 130 creates an object by sprite. 131 and 133 concern corpse creation and removal. [132](protocol/packets/game-132-RemoveItemFromSquare.md) targets a square index. 138 and 139 concern traps and destruction. 142 changes offsets and rotations. [215](protocol/packets/game-215-ChunkObjectStateResponse.md) and [216](protocol/packets/game-216-ChunkObjectStateRequest.md) concern chunk state. |
| Instance properties | [136](protocol/packets/game-136-ItemStats.md) covers item statistics. 140 and 141 concern carried and world alarm clocks. 143 updates activation. 146 concerns container mod data. [149](protocol/packets/game-149-SyncItemFields.md) updates item fields. 150 concerns item mod data and 151 weapon fields such as ammunition and chamber state. |
| Object presentation and devices | [197](protocol/packets/game-197-SyncIsoObject.md), [199](protocol/packets/game-199-ObjectModData.md), [200](protocol/packets/game-200-ObjectChange.md), [205](protocol/packets/game-205-UpdateItemSprite.md), 206 and [211](protocol/packets/game-211-UpdateOverlaySprite.md) cover object state, metadata, sprite, color and overlay. [210](protocol/packets/game-210-SyncEquippedRadioFreq.md), [295](protocol/packets/game-295-RadioDeviceDataState.md) and [297](protocol/packets/game-297-SyncRadioData.md) concern radios. |
| Item use and simulation | [90](protocol/packets/game-090-EatFood.md) uses food. 91 affects thirst. 92 and 98 concern burning a corpse and reading an annotated map. 99 handles a fallen helmet. 58 and 65 reference items in animal interactions and tracking. 152–158 concern player hits, 174 an empty shot, 175 checks footwear on glass and 179 checks the primary hand for a looped weapon sound. [22](protocol/packets/game-022-PlayerDeath.md), [53](protocol/packets/game-053-ZombieDeath.md) and 64 concern death. |
| Inventory services | [220](protocol/packets/game-220-AddItemInInventory.md) delivers a separate inventory addition. 221 inspects inventory and 224–226 request, remove or update another player's item under `InspectPlayerInventory`. [305](protocol/packets/game-305-DebugRemoveItem.md) requires `EditItem`. These permissions cannot be inferred from a requested ID. |
| Trade | [261](protocol/packets/game-261-RequestTrading.md) requests a trade. 262 and 263 accept or reject. 264 and 265 change offers. [266](protocol/packets/game-266-TradingUIUpdateState.md) changes trade state. A displayed offer proves no committed ownership transfer. |
| Lists and entity resources | 300 routes a grouped item list to a recipient or the reference game's item-list event. [301](protocol/packets/game-301-GameEntity.md) addresses entity components including inventory items. 302 synchronizes an entity resource. |

An accepted pair can offer up to eight eligible unequipped root instances per
side. Bags and movable cartons are excluded. Both participants have to seal
the current offers. A change to either list clears both seals. Before the
writer receives a finalization, loss of eligibility or range can still abort
the exchange. Once submitted, both character updates and the
[transfer journal](SERVER.md#trade-history) share one SQLite transaction.
Only a successful commit authorizes inventory receipts. Test coverage uses
two simulated sessions. The complete stock UI sequence is **UNVERIFIED**.

### Following an instance across messages

In the [T recording](protocol/packets/README.md#two-player-observations)
the actor takes a schoolbag at T2350. Its [version-253 record](protocol/packets/game-125-AddInventoryItemToContainer.md#carried-bag)
has two children and distinct values for the bag item ID and internal
container ID. The [bag transfers](protocol/packets/game-120-ItemTransaction.md#carried-containers)
address the former. A third child enters at T3768 and leaves at T3855
with unchanged bytes. The original second child leaves at T3903 with
the same instance ID and an added rotation block. It returns to the
root inventory at T3968. Comparing whole records for permanent identity
would lose this relationship.

`InventoryItem.save` stores deviations from defaults using masks. A
change to a custom weight, condition, repair count, attachment, color,
mod table or placement can change the length of the record and enclosing
groups. A definition supplies the default condition and item-specific
interpretation. `CompressIdenticalItems` can encode matching state once
while retaining each distinct ID. T2508 includes eleven instances in
one group. The current grouped codec handles up to two. Full support
needs bounded decoding of the total expanded count and byte size across
all descendants, verification of each unique ID and a consistent view
of nested ownership, weight and capacity.

## Carried schoolbags

Ruzoid recognizes [schoolbags](protocol/packets/game-125-AddInventoryItemToContainer.md#owned-schoolbags)
in saved characters and on the floor. The dictionary appends this type
without shifting any starter keys. Creation does not accept a schoolbag
from the editor or grant a free one. Only the server constructs item bodies.

The root inventory keeps references to items held in one or both hands.
They resolve to the same owned instances after an insertion, removal or
save. A carried bag may stay equipped as its contents change. Public hand
updates omit the contents, and observers see only the worn appearance.
The private version-253 projection includes the entire owned subtree.

A direct move checks the immediate parent, every ancestor and the destination.
The current safety limits are two levels of bags, 32 instances including
descendants, 4096 bytes per item record and 15 weight units per schoolbag.
A cycle or invalid replacement leaves the original tree untouched.
The [server tests](../crates/server/tests/unit/udp/replication/items/bags.rs)
exercise ownership changes and SQLite rollback. [Hand tests](../crates/server/tests/unit/udp/replication/items/hands.rs)
check the observer projection, generation changes and release before drop.
Other portable container types and grouped identical children remain unsupported.

## In-hand crafting

The [handcraft decoder](../crates/protocol/src/equipment/handcraft.rs)
checks two matching references to a single primary inventory item. The
tick owner discards search hints and validates the input, hands, worn
state, recipe, capacity and candidate outputs before
[one policy decision](EVENTS.md). A recipe key cannot execute code.

Supported [recipes](protocol/packets/game-122-NetTimedAction.md#one-input-handcraft-requests)
convert a sheet to sheet rope and back, open boxes of fishing hooks,
adhesive bandages, tongue depressors or shotgun shells, and
[rip clean cotton](protocol/packets/game-122-NetTimedAction.md#ripping-clean-cotton).
For the 25 eligible garments the server selects the yield once from the
covered parts and verified Tailoring level. Products are pristine.
The 32-instance limit includes all descendants. Excess output causes
a rejection with no partial result or automatic floor drop.

The owner reserves the timed reference even if policy cancels it. Only
duration can change. Client cancellation or departure before submission
discards the candidate. At the deadline the player must still own the
same unequipped item. The [SQLite worker](../crates/server/src/profiles/inventory/craft.rs)
reconstructs the expected replacement and compares the entire character
to the database, preserving independent position checkpoints. It reserves
each new identity and retires the ingredient in the same transaction.
After commit, the owner receives the output groups, input removal and Done.
If any reservation fails, the whole transaction rolls back.

The [owner scenarios](../crates/server/tests/unit/udp/replication/items/craft.rs)
exercise all seven recipes, ordered policy changes, rejection, cancellation,
departure and a collision on the final result. The returning solo client
completed Rip Clothing on a polo and saw two usable rags. **UNVERIFIED** —
live completion of other recipes, ingredient provenance and filter-life mod data. No skill
awards, workbench inputs, dirty materials or arbitrary callbacks are
implemented by this path.

## Moving two simple items

The stock client's [two-entry transfer](protocol/packets/game-120-ItemTransaction.md#two-rags-in-one-transaction)
reserves the entire disclosed slot once. Both loose items must belong to
one direct parent. Only equal canonical types among the ten household goods
and 543 [catalog supplies](#catalog-supplies) qualify. No other dictionary
type, wearable item, carton or bag qualifies. Duration uses one item's
trusted weight in thousandths, bounded to 10–3000 milliseconds. The slot
budget continues to count instances. A held item, a partial fit, duplicated ID or mixed
selection fails before acceptance. The worker compares the entire old
save and slot, then commits the two changes together. The owner gets
ordered per-instance removals and additions. Other viewers see only
the public slot changes. Neither side sees a partially committed pair.

After a restart the same stock client put Rag (2) into a cupboard and
retrieved both with Grab All. The original IDs stayed in order. The
inventory lost 0.20 weight and the cupboard gained 0.20, then both
returned to their original weights. Other simple types and a second live
observer remain **UNVERIFIED** with the stock client.

## Bags on the ground

The server accepts [a direct child transfer](protocol/packets/game-120-ItemTransaction.md)
between the authenticated root inventory and a placed schoolbag. The
ground endpoint names the parent instance and the exact square. The entry
identifies the child. Taking the entire parent uses a separate request.
Both trees must have disjoint IDs before the change. Depositing an equipped
child releases its worn slot and hands in the same operation. The server
keeps descendants together and checks both candidate trees before acceptance.

The worker compares the previous character and complete placement in one
SQLite transaction. The placement keeps its original order, offsets and
creation time. A stale record or failed write rolls back both changes.
The owner receives both container updates. Nearby previous viewers receive
only the public child addition or removal, queued behind the original bag.
New viewers get the current placement. Returning viewers receive outstanding
changes in order. A deposit followed by withdrawal of the same child while
out of range cancels out. A withdrawal followed by a deposit may replace a
subtree and retains both messages. This bounds delayed updates per viewer
and bag by the initial and final direct children. Pickup and departure clear
the corresponding subscriptions.

The [server scenarios](../crates/server/tests/unit/udp/replication/items/ground.rs)
use synthetic endpoints. Client behavior on these routes, actual unload
and reload, and the official action duration are **UNVERIFIED**.

## Stationary containers and initial loot

An [embedded address set](../tools/map-discovery.md) identifies 284,929
candidate slots on 259,681 distinct tiles in the Build 42.23.0 base world.
There are 274,160 primary and 10,769 secondary slots. The server searches
read-only records by X, Y, Z, object index and container index. No item
instances, room names, assets or original chunk data are in the records.
The executable needs no external catalog, map reader or game installation.
The stock client still loads its own terrain. The [furniture layout](CARTONS.md)
resolves changes to supported boxes, crates and small chests before base lookup. A known
stack can have multiple independent storage keys on one tile. The server
can authorize access to each slot but never moves a stacked object.
Doors, panes and storage on the same square have different object indices.
Eleven upper-floor placements have a storage object at index zero.

The [additional storage](protocol/packets/game-134-RequestItemsForContainer.md#additional-stationary-storage)
index marks 64,670 slots without a loot rule, including 220 primary
and 170 secondary refrigerated compartments. They begin
empty even in rooms that specialize other Storage slots. A player can
deposit items and retrieve them through the usual transfers. Existing
saved capacities and contents take priority. If an older save has loose
items on the same square, collect them before opening the container.
The [appliance subset](protocol/packets/game-134-RequestItemsForContainer.md#appliance-storage-and-nearby-devices)
supports storage in ovens, microwaves, wood stoves and barbecues.
Opening these compartments does not activate the appliance or cook food.
The [shared order](protocol/packets/game-134-RequestItemsForContainer.md#shared-object-order)
preserves every previous address. One wall-mounted fireplace now resolves
independently of its shelves. A previously saved slot keeps its original
contents and limit of 10. First access on a fresh world gives the fireplace
20 places and the shelves 10, both empty.

The [passive index](protocol/packets/game-134-RequestItemsForContainer.md#passive-trough-references)
classifies 2,874 more declarations, bringing the census to 287,803.
Of these, 2,223 are typed owner candidates, 231 link to a unique owner,
four lack a matching owner and 416 have no explicit feeding trough class.
These addresses grant no ordinary storage. Saved registrations there retain
their contents and item identities without automatic publication or seeding.
The map cannot establish live fluid state or prove that a trough has an
item compartment at a specific time.

The [static reach index](../tools/map-discovery.md#interaction-masks) checks
confirmed walls in addition to distance and floor, including both ends of a
diagonal. The tick rechecks reach after movement before disclosure and
transfer submission. The test applies to the current furniture position.
It is a validation step in the existing action and fires no separate event.

On a valid [134 request](protocol/packets/game-134-RequestItemsForContainer.md)
the tick authorizes each viewer once. Up to 64 distinct cold requests may be
outstanding, at most eight per session. Concurrent requests share one worker
job. An immediate SQLite transaction checks the active reset and the exact
address. On first access it inserts the slot, reserves unique item IDs,
writes version-253 records and marks the slot initialized, including an
empty roll. Failure rolls back everything. A disconnect after submission
can leave a valid initialized slot but grants no access to the next session.
On restart the server checks all stored identities including nested children.
It materializes mapped snapshots on demand. Only [optional extension slots](SERVER.md#stationary-containers)
load eagerly and may request a single initial schoolbag.

[Distribution version 1](../crates/world/src/loot.rs) derives independent draws
from the full world seed and address. The storage and room profile determines
the empty chance, maximum draw count and relative item weights. Rolls sample
without replacement and respect the server capacity. Ten stocked profiles
cover wardrobes, dressers, school and gym lockers, clothing stores, general
storage, offices, laundry, kitchens and bathrooms. The original 54 types are
43 garments, one schoolbag and [ten household goods](protocol/packets/game-125-AddInventoryItemToContainer.md#plain-household-items).
An independent version-one supply draw can replace the first item with
a room-appropriate [catalog supply](#catalog-supplies). General storage
also has a chance to draw from the complete approved supply list. This
preserves empty slots, counts and capacity prefixes. Existing initialized
containers are never rolled again.
Refrigerators and freezers start empty. Food, combat loot beyond the reviewed
construction tools, spoilage, item condition variation, liquid-bearing loot
and automatic refill are outside this version.
The distribution is specific to Ruzoid. Changes to weights affect only
uninitialized slots.

The tick caches each encoded initial disclosure. A character move compares
the current slot capacity, ordered records and character snapshot, then changes
one storage row and the character together. A move reserves the whole square,
including any other container slots. Disconnected or out-of-range players
lose unsubmitted moves. The tick updates its cached contents after commit.
Known viewers outside interaction range receive coalesced changes on return.
The [server scenarios](../crates/server/tests/unit/udp/replication/items/stationary.rs)
exercise two competing generations and depletion across startup.

An isolated Windows executable check registered one synthetic slot with an
initial schoolbag and rejected a duplicate registration and unknown item.
The server answered a loopback RakNet ping on each of two starts. After
each forced stop, SQLite reported a clean integrity and foreign-key check
and one identical item ID and record. No stock client or in-flight write
was involved. Separately, a stock client in session W confirmed initial
contents and transfers between a mapped container and player inventory.

[Cold access tests](../crates/server/tests/unit/udp/replication/items/discovery.rs)
exercise shared generation, transfer contention, restart, transaction rollback,
a lost session and dictionary compatibility. A session retains 64 disclosures.
A new disclosure can evict an older one outside reach. The last departure
releases a mapped snapshot after any pending transfer. A fresh request is
required after eviction. A client with a stale explored flag may fail to
request it. Client cache behavior and rendering are **UNVERIFIED**.
For liquids see [source and item balances](FLUIDS.md).

### Construction supplies

On the first visit to an eligible general storage slot, an independent
seeded draw can append one complete bundle. Six of 32 outcomes offer two
planks and four individual nails, three offer a hammer, two a crowbar,
and one each a sledgehammer or its alternate model. The remaining 19
offer nothing. The bundle must fit both the remaining instance count
and nominal weight budget. Clothing racks and storage with no approved
loot profile never receive this draw. Existing saved contents and the
other rolls remain unchanged. These frequencies are Ruzoid policy.

The [five pristine tools](protocol/packets/game-125-AddInventoryItemToContainer.md#pristine-construction-tools)
retain their weapon fields on storage, transfer and rejoin. Each moves
individually. [Hand selection](protocol/packets/game-122-NetTimedAction.md#equipping-construction-tools)
requires one hand for the hammer and both hands for either sledgehammer.
The crowbar and plank permit either grip. Nails remain ordinary supplies.
Damage, repairs, attachments and stock-client verification of newly generated
tool records are **UNVERIFIED**.

### Direct storage moves

The [rack filter](protocol/packets/game-120-ItemTransaction.md#clothing-rack-deposits)
identifies 3,689 physical clothing racks, including 64 initially empty ones.
They accept clothing from the supported catalog. A wearable schoolbag is
a container. Its contents cannot be deposited there as a single bag.
The same condition applies to a transfer from another slot or the floor.
Existing contents remain visible and removable. Initial loot is unchanged.

The [stock requests](protocol/packets/game-120-ItemTransaction.md#direct-transfers-involving-stationary-storage)
in V236 and V386 transfer a child from a carried bag or a whole loose item
to a stationary slot. The actor needs an authorized view of the current
slot revision. The tick checks the carried item's immediate parent or the
visible floor placement and stages the exact item tree. A withdrawal into
a carried bag uses the existing capacity and ancestry checks.

A floor deposit reserves both tiles through settlement. The tick checks
both distances again before submitting the job. The worker claims the exact
placement, shifts later floor indices and inserts the item into the slot
in one immediate transaction. This route skips character serialization
and writes. After commit the actor receives the removal and addition before
Done. Other viewers get only updates for their authorized endpoints.

W617 and W643 move a direct child between two stationary slots. Each
slot needs a current authorized view. The tick reserves both squares,
checks both again before submission and pins the destination as well as
the source during the write. SQLite compares the ordered contents at the
original storage keys even for relocated objects. W1061, W1147 and W1177
target the floor instead. A drop uses the same square reservations, global
placement budget and checks on earlier visible objects as other drops.
Both routes commit without rewriting the character. A failed second write
restores the original source ownership.

The [server tests](../crates/server/tests/unit/udp/replication/items/stationary.rs)
exercise movement through both endpoints, rollback and replay protection.
**UNVERIFIED** — stock client acceptance of successful direct moves.

## Current ownership checks

* Startup reads one character at a time for the active reset before opening
  UDP. A temporary SQLite table on the same connection reserves each
  `(reset_id, item_id)` pair from inventories and the floor, including all descendants. The worker
  rejects invalid records, conflicting identities and inconsistent floor
  insertion order. It never picks a winner or renumbers persisted items.
  Old test worlds made by copying characters may fail this check. Preserve
  the original database and use independently created characters for tests.
* Creation reserves all generated IDs in the transaction that inserts the
  character. A random ID collision rolls back the whole creation. The
  requesting session closes without a creation reply and a later attempt
  can generate a different range. The process can continue serving others.
  The index contains only reserved keys. A transfer preserves the set of
  keys and needs no change to that index.
* The tick stages an authorized operation on an isolated inventory.
  [Policy callbacks](EVENTS.md) run at the action owner. Storage receives
  server-generated snapshots, never a client-supplied replacement. One
  blocking worker serializes writes. A successful response depends on a
  committed transaction, including any associated floor mutation.
* The worker opens an immediate transaction and compares the stored
  character to the previous snapshot, allowing only the 12 position bytes
  to differ. It preserves the latest checkpoint. For a floor transfer the
  snapshots must differ in size by one complete group containing the
  exact item record. The inventory parser and tick enforce membership,
  equipment and capacity constraints before submission.
* A drop inserts the record and its [cached placement](protocol/packets/game-129-AddItemToMap.md).
  A pickup conditionally deletes the matching world, instance, square,
  record and placement. If another claim already consumed it, the entire
  transaction fails. Removing an earlier object shifts later indices on
  that square. The same transaction updates their cached placements in
  insertion order, affecting at most 15 other rows. A failed update rolls
  back the claim and character replacement together.

The durable tables and account schema version are unchanged. Only the
running server may write game state. The connection-local index cannot
coordinate multiple servers modifying one database. After a restart
the committed tables rebuild the index. A client disconnected after
commit but before receiving the result must reload its character.
Uncommitted position checkpoints can be lost separately. See the
[transaction tests](../crates/server/tests/unit/profiles/inventory.rs)
and [identity tests](../crates/server/tests/unit/profiles.rs). The startup
test reconstructs 1024 synthetic single-garment inventories and one floor
item, then checks a conflicting instance and an incorrect square index.
It exercises offline storage without admitting network players.

## Scaling and a possible migration

At present, a save is bounded to 32 KiB and 32 garments. The floor is
limited to 16 items per square and 4096 per reset. Startup scans the
active characters and floor once, retaining one temporary key per instance.
This avoids scanning offline inventories on every creation or transfer.
Each action still serializes two character snapshots and writes the new
one. A placement duplicates the item bytes in the message cache. Movement
updates also rewrite the character blob. Large inventories, dense chunks
and login bursts on the shared worker can make those costs significant.

Before lifting these bounds, measure queue delay, serialized bytes, page
writes, restart time and peak resident memory with both sparse and crowded
worlds. Keep the 128-player admission limit independent of simulation
benchmarks. A future schema could use the following ownership model.

| Record | Key and invariant | Expected write pattern |
| --- | --- | --- |
| Instance | Unique world and instance ID, type, bounded state, revision and one mandatory location | Compare the expected location and revision when moving. Change state only when a property changes. |
| Location | Stable ID with one kind, such as character inventory, bag, world container or floor square | Index by owner or world chunk and square. Preserve a deterministic order within the location. |
| Equipment | Character and slot referencing an owned instance | Validate the inventory reference and remove invalidated slots in the same transaction. |
| Character | Non-inventory fields, position and revision | Batch position checkpoints separately and assemble the version-253 projection when required for entry. |

Moving a bag should update its parent location once. Check the destination
ancestry for cycles, depth, effective weight, capacity, access and world
identity before writing. Load only relevant chunks with bounded queues.
Cache encoded messages by revision and discard obsolete deliveries on
pickup or visibility changes. Coalesce only updates whose intermediate
states have no outstanding acknowledgments or durable outcomes.

Such a migration needs a backup, a versioned transaction, validation of all
existing records, a conflict report, and byte comparisons of reconstructed
profiles and placements. Keep one authoritative representation after the
switch. Test process interruption before and after commit and reconnect
from the surviving state. **UNVERIFIED** are power-loss recovery on the
deployment filesystem, long-running worker latency and scale beyond the
current caps. This design does not introduce new tables on disk.
