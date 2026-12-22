# RequestItemsForContainer

[Packet index](README.md#two-player-observations) · Game ID 134 · `86 00 86` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 17 | 1 | R | 30288 | 30288 |

Reference: `PacketTypes.PacketType.RequestItemsForContainer` and `RequestItemsForContainerPacket`. Observed sizes are samples, not protocol limits.

## Initial contents of a dead body

N30288 requests the contents of a corpse. The client sends the following
fields after the envelope, using big-endian integers.

| Type | Meaning |
| --- | --- |
| i16 | Connection-local player slot, zero in this request |
| u8 | [ContainerID](game-120-ItemTransaction.md) kind 1, dead body |
| i32, i32, i8 | Tile X and Y and signed floor Z |
| i16 | Nonnegative index in the square's static moving objects |

`RequestItemsForContainerPacket.processServer` ignores an absent or
already explored container. Otherwise it marks the container explored,
fills it and sends [125](game-125-AddInventoryItemToContainer.md) to
nearby clients. N30289 has the same target and seven item groups.
`ContainerID.findObject` resolves this index in a different list from
[132](game-132-RemoveItemFromSquare.md).

The [decoder test](../../../crates/protocol/tests/container_request.rs)
checks this pair. Ruzoid has no authoritative corpse or loot state.
Decoding alone grants no access and creates no open or close event.

**UNVERIFIED** — Other target kinds for this request, the relationship
between opening a UI and sending 134, and a close notification.
