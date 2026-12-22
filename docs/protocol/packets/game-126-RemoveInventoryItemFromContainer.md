# RemoveInventoryItemFromContainer

[Packet index](README.md#two-player-observations) · Game ID 126 · `86 00 7e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1 | 12 | 1 | RO-1 | 2337 | 2337 |
| N | Server | 21 | 12–23 | 2 | RO-1 | 7795 | 40012 |

Reference: `PacketTypes.PacketType.RemoveInventoryItemFromContainer` and `RemoveInventoryItemFromContainerPacket`. Observed sizes are samples, not protocol limits.

## One item removal

`RemoveInventoryItemFromContainerPacket` writes a
[ContainerID](game-120-ItemTransaction.md), a signed i16 count and
the i32 item instance IDs. Every observed message is from the server with
count one. N7795 uses a player inventory, taking 12 bytes. N7889 and
N7890 use an object container, taking 23 bytes. This notification carries
no serialized item body. The client must already know the container.

**UNVERIFIED** — multiple removals and privileged client edits.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
