# DebugRemoveItem

[Packet index](README.md#two-player-observations) · Game ID 305 · `86 01 31` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 12 | 1 | RO-1 | 15211 | 15211 |

Reference: `PacketTypes.PacketType.DebugRemoveItem` and `DebugRemoveItemPacket`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

A privileged client requests item removal. RemoveInventoryItemFromContainerPacket
resolves the container, updates contents and sends removal notifications to relevant
peers or a contested-items response to the caller.

ContainerID starts with a u8 type and the fields listed below. It is followed by i16 count and i32 instance IDs. Player inventory (7) uses an
i16 local slot and carried bag (8) adds an i32 bag ID. World variants start with i32
X and Y and i8 floor. Body (1) and object (3) add an i16 index, world item (2) adds
an i32 instance, object container (4) adds two i16 indices, vehicle (6) adds i16
vehicle and part, vehicle item (5) adds an i32 instance after those and floor (9)
adds i8 count of extra i32 XY pairs.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.DebugRemoveItem` and
DebugRemoveItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
