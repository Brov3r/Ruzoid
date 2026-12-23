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
