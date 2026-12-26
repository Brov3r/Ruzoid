# SyncVisuals

[Packet index](README.md#two-player-observations) · Game ID 18 · `86 00 12` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 1387 | 1 | RO-0 | 1877 | 1877 |
| M | Server | 32 | 1157–3917 | 13 | RO-0 | 1378 | 7100 |
| N | Client | 6 | 1157–1165 | 2 | RO-0 | 10125 | 30243 |
| N | Server | 16 | 1157–1847 | 5 | RO-0 | 10127 | 30245 |

Reference: `PacketTypes.PacketType.SyncVisuals` and `SyncVisualsPacket`. Observed sizes are samples, not protocol limits.

## Layer details

A [ConnectionPlayer](game-016-HumanVisual.md) i16 and a u8 layer count
precede a list in the current clothing order. `SyncVisualsPacket` sends
18 body regions per layer. Each region has four one-byte flags for
basic, denim and leather patches and a hole, followed by f32 dirt and
blood fractions. The patch count is zero. Clothing is present, followed
by two f32 overall dirt and blood levels and an i32 condition. This uses
230 bytes per layer for the observed cases.

A final boolean indicates whether a primary hand weapon contributes its
i32 instance ID and f32 blood level. Five layers without the weapon take
1157 bytes in N29149 and N10130. The same count with a weapon takes
1165 bytes in N10125 and N10127. N10141, N14532 and N14534 contain six,
seven and eight layers. Ruzoid bounds this list at 32 layers and requires
the entire declared region sequence before reading a weapon.

`SyncVisualsPacket.parse` applies layers **by position**, with no garment
instance ID per layer. Its final condition belongs to the corresponding
clothing, while the optional weapon has a separate identity. The stock
server relays the update to other players and the receiving client
refreshes its model on the next frame. The ordered channel shared with
[SyncClothing](game-017-SyncClothing.md) matters when the clothing list
changes. A valid layer count does not prove ownership or authorize a
client-supplied repair. Ruzoid does not import those fields into a save.

T630 and T850 supply four layers (927 bytes) after removal. T747 and
T946 restore five layers (1157 bytes) after wearing a garment. Each
follows ID 17 and precedes [Done](game-122-NetTimedAction.md).
The client rejects a count different from its current list.

W826 and W919 complete split Ruzoid messages with nine layers in 2065
bytes. Client log frames 3686 and 4154 report eight current layers.
The preceding [clothing lists](game-017-SyncClothing.md) W824 and W917
contained incompatible items. W732 and W862 carry seven garments and
one schoolbag in 1835 bytes. Ruzoid resolves exclusions before producing
either list, so the count and the ordered condition records both describe
the surviving layers. These Ruzoid outputs do not establish wire coverage.

In T2372 a sixth item is a schoolbag. T2374 has 1375 bytes. The last
layer retains the region data and empty patch count but has a false
clothing flag and omits the final 12 bytes for levels and condition.
This 218-byte form is outside the fixed clothing-layer codec.

## Server generation for pristine inventory

`IsoPlayer.getItemVisuals` uses the ordered worn list for the local
player. A remote player uses the sequence previously supplied through
[SyncClothing](game-017-SyncClothing.md). `WornItems.setItem` inserts
each item by the human body location order in `BodyLocations`.
Ruzoid follows the same order for public layers in both messages,
independently of the current inventory indices.

`SyncVisualsPacket.write` emits zeroes for all 216 bytes of clean
regions and for the patch count. The following clothing marker is
one for a garment and zero for the schoolbag. A garment adds two
zero f32 levels and a big-endian i32 condition. `Item` initializes
condition to the definition's maximum, which defaults to 10.
Of the 43 supported starter definitions in Build 42.23.0's generated
item scripts, only `Shoes_TrainerTINT`, `Shoes_Strapped` and
`Shoes_Random` override that maximum, all to 24.
The schoolbag is an InventoryContainer and omits the condition block.

The final flag is zero when holding a garment or schoolbag. With an
empty worn list and no primary weapon the entire
server message is seven bytes including the game header, OnlineID,
zero layer count and zero weapon marker. No client condition data
is applied. **UNVERIFIED** — empty-list delivery and generated layer
order after transfers on stock clients.

## Client reconciliation

When a [wear action](game-122-NetTimedAction.md#replacing-a-worn-garment)
replaces one occupant, the projection contains the new garment only.
Two identical item types still have distinct instance IDs in ID 17.
The layer count can stay constant while the wearer changes items.

The server checks primary-slot reports against the pristine layer projection.
The comparison follows the per-layer clothing marker, so a bag consumes 218
bytes and a garment consumes 230. A zero count still requires the weapon
marker. The fixed-size clothing codec retains its original scope. The report
reader validates the optional weapon fields even though a supported starter
inventory has no weapon. No reported condition, blood, dirt or item identity
is written to the inventory. Divergence can trigger the private ordered
[layer correction](game-017-SyncClothing.md#client-reconciliation).

**UNVERIFIED** — client-originated empty and mixed bag reports and the
client's response to a corrective pair outside a timed action. The checks
use the shared parser and writer in `SyncVisualsPacket`, the N garment
fixtures and the T2374 server layout.

[Synthetic generation checks](../../../crates/protocol/tests/hand_state.rs)

**UNVERIFIED** — extra patch records and other non-clothing layer types.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)

## Primary construction tool

`SyncVisualsPacket.write` checks the primary slot for a HandWeapon.
For a [pristine tool or plank](game-125-AddInventoryItemToContainer.md#pristine-construction-tools)
Ruzoid sends a true byte, its i32 instance ID and f32 blood level zero.
This suffix occurs once for a shared item and is absent for a secondary
tool alone. The stock N10125 fixture verifies the suffix and layer order.
The server checks the same fields on incoming reports without applying
the reported identity or blood. **UNVERIFIED** for the specific tool
models on a live client.
