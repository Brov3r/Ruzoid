# SyncItemFields

[Packet index](README.md#two-player-observations) · Game ID 149 · `86 00 95` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 134 | 1 | R | 30062 | 30062 |
| N | Server | 4 | 122–204 | 3 | R | 9228 | 10135 |

Reference: `PacketTypes.PacketType.SyncItemFields` and `SyncItemFieldsPacket`. Observed sizes are samples, not protocol limits.

## Inventory field update

The observed form starts with a [ConnectionPlayer](game-016-HumanVisual.md)
and a [player inventory](game-120-ItemTransaction.md) belonging to the
same actor. The next seven i32 values describe instance ID, condition,
head condition, remote control ID, uses, ammunition and repair count.
A tainted-water flag precedes three f32 levels for wetness, dirt and
blood. A custom-color flag and packed i32 color precede f32 hunger
change, actual weight and weight, then an i32 read-page count.

`SyncItemFieldsPacket` writes a custom-name boolean, a byte page count
and UTF text per page, an i32 attached slot and two UTF attachment
strings. There is no custom name or fluid block here. **Sharpness
has no presence flag.** Its presence depends on the item definition.
Ruzoid supports the layout without that field. The caller must enforce
this assumption against the authoritative inventory.

The mod-data flag is set. The ordinary Kahlua table contains one or two
string pairs, followed by the favorite flag and a visual flag. An item
visual has 18 region masks. Bits 0 through 3 indicate patches and holes,
bits 4 and 5 add f32 dirt and blood respectively. A zero patch count
and false map flag terminate these messages. N30062 carries a visual.
N9228 carries one custom page. N9456 and N10135 have neither.

## Authority and direction

`SyncItemFieldsPacket.processClient` updates an existing item by instance
ID, including uses, ammunition, condition, weight and type-specific state.
The server handler uses its current ammunition count. It applies a subset
of requested properties such as condition, attachment metadata, favorite
and name. Full clothing restoration requires `Capability.EditItem`.
The server can relay changes for a container with a source square and no
parent. A full record must never be treated as an inventory grant. Ruzoid
does not apply client-supplied state blocks or script tables.

See also `PacketTypes` entries 34 (clothing wetness), 136 (item stats),
143 (activation), 150 (mod data) and 151 (hand weapon fields). These
are separate messages with their own validation requirements.

**UNVERIFIED** — sharpness, custom names, fluids, maps, patch records
and other mod-data layouts.

## Source-derived fluid variant

For either sender, `SyncItemFieldsPacket.write` and `parse` put a boolean
immediately after the two attachment strings. A true value inserts the
version-253 [fluid component](game-136-ItemStats.md#fluid-component)
before any definition-dependent sharpness and the mod-data flag. The
stock reader resolves the item and requires a matching fluid component
to consume the block. The independent tainted-water flag near the start
of the message does not select this layout.

Ruzoid validates the component within the existing non-sharpenable
inventory variant and retains the original item fields. Mod data can be
absent on this variant. The codec grants no ownership or authority
to replace a balance. **UNVERIFIED** on the wire. The [synthetic
tests](../../../crates/protocol/tests/fluids.rs) are excluded from captured
coverage. All three original fixtures keep their false fluid flag.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)

## Pristine supply reconciliation

`InventoryItem.syncItemFields` sends the player's own item to the server
on the local client and to the owner on the server. `SyncItemFieldsPacket`
checks that the instance exists in the named container. The receiver
applies the ordinary item fields even when no mod table or visual follows.
The owner's `setFavorite(boolean)` does not request another sync.

The fixed form is 86 bytes including the envelope. Both references are
slot zero on input and the owner's OnlineID on output. The 74 bytes
after the instance ID have these offsets in the no-attachment form.

| Offset | Fields for a fresh non-sharpenable ComboItem |
| ---: | --- |
| 0 | Six i32 values for maximum condition, zero head condition, remote ID −1, one use, zero ammunition and zero repairs |
| 24 | False tainted flag, zero wetness, dirt and blood, false custom color, packed ABGR `ff000000`, zero hunger change and food weight |
| 50 | f32 script weight, zero i32 read count, false custom name and zero pages |
| 60 | i32 slot −1, two empty UTF strings |
| 68 | Absent fluid and mod data, false favorite, absent visual, zero patches and absent map |

`Item.InstanceItem` sets condition from `ConditionMax` (default 10) and
weight from the script. `InventoryItem.load` initializes the remaining
saved values before applying overrides. The admitted plain record carries
only initialization and wet cooldown. Its scripts have no attribute or
fluid components. `SyncItemFieldsPacket.setData` fills the clothing,
weapon, food and literature fields only for those classes. A fresh
`Color()` is opaque black. The client ignores these class-specific
fields on ComboItems, so differences there do not trigger a response.

Ruzoid checks only the 543 registered catalog supplies in the confirmed
sender's root inventory, outside pending writes and timed interactions.
A differing condition, remote ID, uses, ammunition, repairs, weight, slot or
favorite causes a private Reliable 149 rebuilt from the stored item and
its dictionary entry. Matching reports have no reply. This reconciliation
policy changes neither the character nor the database. It cannot grant an
item, edit a favorite, introduce attachments or relay script data. Other
layouts, unresolved instances and foreign slots receive no correction.

**UNVERIFIED** on the wire for this 86-byte subset and the stock client's
reaction to the correction. The private discrepancy check is Ruzoid policy.
The N fixtures above all contain mod data and remain separate from the
[source-based checks](../../../crates/protocol/tests/household.rs).
