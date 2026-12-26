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

On the client, `SyncClothingPacket.processClient` refreshes worn items,
requests a model rebuild on the next frame and raises `OnClothingUpdated`.
For a remote survivor the packet also rebuilds the list of item visuals.
Ruzoid can produce this same snapshot for a newly worn layer and for
removal. Before a wear decision it checks that the saved instance exists,
is currently unworn, has a supported canonical slot and fits the version-253
save. The saved worn table references the item's existing group index.
The actor's current state supplies every field in the outgoing list.
An incoming snapshot alone cannot complete a timed operation.

`WornItems.setItem` removes incompatible items even when their locations
have different names. The human rules in Build 42.23.0 `BodyLocations`
are symmetric (`BodyLocationGroup.setExclusive`). Among the supported
locations all distinct pairs of trousers, shorts, skirts and dresses
exclude each other except skinny trousers and a long skirt. Either
dress location also excludes both shirt locations, but not a T-shirt
or tank top. The server derives these locations from its dictionary.
An authorized [wear request](game-122-NetTimedAction.md#replacing-a-worn-garment)
replaces the single occupant and removes conflicting references in
other slots in the same candidate. A report cannot perform this swap.
The displaced items stay in their owner's root inventory.

W824 and W917 are **faulty Ruzoid responses** after the stock client
requested a long skirt and then denim shorts. They list both under
`base:longskirt` and `base:shortpants`. The client retained eight of
nine layers and rejected the subsequent [visuals](game-018-SyncVisuals.md).
These server responses are negative evidence only. **UNVERIFIED** —
live delivery after the correction and stock-server handling of the
other conflicting pairs.

T629 and T849 supply four worn layers after removing a garment. T745
and T944 restore the five-layer list after [wear](game-122-NetTimedAction.md).
The official server sends the changed list before the layer details.
There was no client ID 17 to initiate either of these changes.

## Public projection

`SyncClothingPacket.ItemDescription` reads attributes from a worn
inventory instance, including an equipped container. Its patch writer
uses count zero for non-clothing items. The schoolbag entry at T2372
therefore has the ordinary public fields and no nested records.
For a remote player the client resolves an absent item from its type,
sets its instance ID, applies the visual fields and rebuilds the model.

Ruzoid orders public layers by the supported `BodyLocations` positions
so [SyncVisuals](game-018-SyncVisuals.md) refers to the same sequence
for the owner and observers after a transfer. The root inventory and
its saved indices retain their independent order. With no layers, the
writer emits the actor and a zero count only. The client reconciles
the list against zero entries, removing prior layers.

## Client reconciliation

A primary-slot report is an observation of the last committed layers.
Ruzoid compares all instance IDs, types, locations, textures and tints in
render order. An empty report must end after the count. Only a timed action
or transfer can change equipment. A well-formed mismatch outside an item
action can trigger an owner-only ordered pair of 17 and
[18](game-018-SyncVisuals.md#client-reconciliation), both built from the
same inventory. This uses the client reconciliation path described above.
The tick reserves both delivery slots together. Unsupported layouts and
other local slots receive no reply.

**UNVERIFIED** — live corrective delivery, empty-list delivery and appearance after a reordered
transfer. [Synthetic checks](../../../crates/protocol/tests/hand_state.rs)
exercise the empty and schoolbag forms.

**UNVERIFIED** — nonempty tailoring patches and modded locations.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
