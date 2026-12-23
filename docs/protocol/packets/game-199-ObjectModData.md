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

**UNVERIFIED** — Table keys, ownership checks and reconciliation.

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
parses those tables for offline checks. Authentication does not grant
permission to overwrite character attributes or equipment through
arbitrary mod data. Ruzoid drops the report before the game queue,
with no reply or relay. Other keys and client reconciliation remain
**UNVERIFIED**.
