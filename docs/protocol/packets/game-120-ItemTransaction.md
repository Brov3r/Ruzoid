# ItemTransaction

[Packet index](README.md#two-player-observations) · Game ID 120 · `86 00 78` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 30 | 1 | RO-1 | 2330 | 2330 |
| M | Server | 2 | 38 | 1 | RO-1 | 2333 | 2339 |
| N | Client | 9 | 33 | 1 | RO-1 | 7767 | 31287 |
| N | Server | 18 | 41 | 1 | RO-1 | 7771 | 31303 |

Reference: `PacketTypes.PacketType.ItemTransaction` and `ItemTransactionPacket`. Observed sizes are samples, not protocol limits.

## Single-item transfer

After the envelope, `ItemTransactionPacket` uses a one-byte transaction
ID, a one-byte state, a [ConnectionPlayer](game-016-HumanVisual.md) i16,
an i32 entry count of one and the i32 item instance ID. The source and
destination follow. Numeric fields use big endian.

| ContainerID kind | Fields after the type byte |
| --- | --- |
| 1, dead body | i32 X and Y, i8 Z, i16 index. Observed in [additions](game-125-AddInventoryItemToContainer.md) only. |
| 4, object container | i32 X and Y, i8 Z, i16 object and container indices |
| 7, player inventory | i16 ConnectionPlayer |
| 9, floor | i32 X and Y, i8 Z, u8 additional square count zero |

The client request has state 1 and a zero option byte. Server accept and
done states 2 and 3 use option 4 and append an i64 duration. N7767,
N7771 and N7795 move an item from inventory to an object. N7850, N7855
and N7890 reverse the direction. Each exchange uses 33, 41 and 41 bytes.
M2330, M2333 and M2339 use a floor destination, taking 30, 38 and 38 bytes.
The inventory player must match the actor. A transfer requires separate
world validation and ownership checks.

## Inventory to floor

The complete M exchange uses reliable ordered channel 1. The server
uses the actor's OnlineID for both the actor and the inventory owner.

| Frame | Milliseconds since request | Message |
| --- | ---: | --- |
| M2330 | 0 | Client transfer from primary inventory to one floor square |
| M2333 | 24 | Server accepts with duration 10 |
| M2337 | 66 | [Remove the instance from inventory](game-126-RemoveInventoryItemFromContainer.md) |
| M2339 | 104 | [AddItemToMap](game-129-AddItemToMap.md), then Done with duration 10 |

This exchange uses a world object for the destination. ID 125 does
not appear. `Transaction` also handles detaching an equipped instance.
The world owner must check ownership, access to the square and placement
before committing the move. The duration is in milliseconds and can
depend on item weight, container type and player modifiers. Ten is the
observed value for this particular transfer.

**UNVERIFIED** — rejection, multiple entries, other container pairs,
directions, offsets and extra strings.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
