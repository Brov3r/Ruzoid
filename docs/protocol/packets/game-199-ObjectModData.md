# ObjectModData

[Packet index](README.md#two-player-observations) · Game ID 199 · `86 00 c7` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 13 | 190 | 1 | RO-1 | 1393 | 6888 |
| M | Server | 180 | 481–514 | 7 | RO-1 | 486 | 17040 |
| N | Client | 2 | 190 | 1 | RO-1 | 10150 | 14556 |
| N | Server | 571 | 190–533 | 9 | RO-1 | 1061 | 47983 |

Reference: `PacketTypes.PacketType.ObjectModData` and `ObjectModDataPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update an object's mod data. A moving-object locator precedes a flag for a nonempty data table and conditional table serialization. An empty table is a distinct case.

The stock receiver resolves the object, clears its prior table and loads
the replacement at save version 253. A false presence flag clears the
table. The stock server forwards accepted updates to relevant clients.
See `ObjectModDataPacket.parse/processServer`, `MovingObject.set/getObject`
and `KahluaTableImpl.load`. Object classes other than the player hotbar
remain **UNVERIFIED** for Ruzoid gameplay.

## Build 42.23.0 reference layout

Both directions. A MovingObject reference and boolean indicate whether a nonempty Kahlua mod data table follows. The receiver resolves the object and synchronizes its mod data. See [Statistics](game-186-Statistics.md) for the primitive table format.

See the [shared hit and object fields](game-152-PlayerHit.md#shared-fields).

Source: `PacketTypes.PacketType.ObjectModData` and `ObjectModDataPacket` (write and parse).

## Equipment reports

V54, V151 and V317 are stock client reports with type 2, player 0
and data present. The outer table contains a nested `hotbar` mapping
numeric slots to names plus `strengthUpTimer`, `strengthMod`,
`fitnessUpTimer` and `fitnessMod` doubles. The observed one-, two-
and three-slot forms are 139, 164 and 190 bytes. The
[reference codec](../../../crates/protocol/src/reference/simulation.rs)
parses the tables. The moving-object prefix for a player is u8 2 and
the player's big-endian i16 OnlineID, followed by boolean 1. This ID
is a world identity, including when sent by the local player.

The outer table has five string keys. The first value is a nested
table of one-based double indices and UTF slot names, in the observed
order `Back`, `SmallBeltLeft`, `SmallBeltRight`. The remaining four
values in the captures are -49970, 0, -49970 and 0 respectively.
They are unrelated to equipment authority. Their units and the meaning
of other values here are **UNVERIFIED**.

## Private equipment reconciliation

Client Build 42.23.0 `ISHotbar.refresh` starts with a back slot and
examines worn items, skipping items in hand. Among the supported worn
types, `Base.Belt2` provides both belt slots in that order
(`generated/items/clothing.txt`, `AttachmentsProvided`). The client
calls `ISHotbar.savePosition` after adding each slot and after removing
obsolete slots. It writes the slot names to player mod data and calls
`transmitModData`. The two-slot V317 report can therefore occur partway
through putting on a belt. It cannot authorize any correction.

Ruzoid accepts only the captured player shapes from a confirmed generation
reporting its own OnlineID. The tick compares the complete one- and
three-slot layouts with committed clothing while the inventory is free.
A divergence queues one private ordered [clothing](game-017-SyncClothing.md)
and [visuals](game-018-SyncVisuals.md) pair. Repeated divergence for the same
equipment is suppressed until agreement. `SyncClothingPacket.processClient`
reconciles worn items and raises `OnClothingUpdated`, which schedules the
hotbar's clothing check. Agreement and intermediate reports are silent.

The report cannot change clothing, attach items, edit skills or supply
an outgoing table. Even a partial ID 199 response would wipe unrelated
keys on the client. Ruzoid neither echoes it nor relays it to observers.
This correction policy is specific to Ruzoid. End-to-end recovery of the
hotbar after a deliberately stale report remains **UNVERIFIED**.
