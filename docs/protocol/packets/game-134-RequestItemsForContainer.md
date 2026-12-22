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

## Interpretation

Request the contents of a container. A player reference and ContainerID identify the requesting survivor and target. The server can return an [inventory list](game-125-AddInventoryItemToContainer.md). An object container uses tile X, Y, floor, object index and container index.

**UNVERIFIED** — Every container type and access validation.
