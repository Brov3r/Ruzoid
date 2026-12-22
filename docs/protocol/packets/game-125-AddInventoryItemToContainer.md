# AddInventoryItemToContainer

[Packet index](README.md#two-player-observations) · Game ID 125 · `86 00 7d` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 53 | 43–1568 | 49 | RO-1 | 10557 | 10683 |
| N | Server | 16 | 35–985 | 13 | RO-1 | 7794 | 39511 |

Reference: `PacketTypes.PacketType.AddInventoryItemToContainer` and `AddInventoryItemToContainerPacket`. Observed sizes are samples, not protocol limits.

## Version-253 item groups

After a [ContainerID](game-120-ItemTransaction.md), `CompressIdenticalItems`
writes an i16 group count. Each group has an i32 instance count and
one item prefixed by its i32 byte length. Additional instances supply
their own i32 IDs after the item. N9649 and N9906 add one inventory
item. N7794 targets an object. N30289 contains seven individual groups
for a dead body. M10559 includes a two-instance group.

The `InventoryItem.save` header is an i16 dictionary index, marker
minus one and i32 instance ID. Ruzoid checks those fields, group
counts, length boundaries and the additional ID. The rest of each
item is a bounded opaque version-253 record. It requires the corresponding
game definition to interpret it. No client item body is accepted on this ID.

**UNVERIFIED** — larger repetition counts, other container kinds and
the item-specific data beyond this header.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
