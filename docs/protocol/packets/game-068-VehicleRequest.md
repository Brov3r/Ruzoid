# VehicleRequest

[Packet index](README.md#two-player-observations) · Game ID 68 · `86 00 44` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 373 | 9 | 1 | R | 572 | 17062 |
| N | Client | 1256 | 9–13 | 2 | R | 1 | 47980 |

Reference: `PacketTypes.PacketType.VehicleRequest` and `VehicleRequestPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request vehicle updates by ID. An i16 entry count precedes pairs of i16 vehicle ID and i16 requested update flags. The receiver chooses vehicle data to send. See [full state](game-069-VehicleFullUpdate.md) and [updates](game-070-VehicleUpdate.md).

## Observed request forms

All requests contain one or two distinct nonnegative vehicle IDs. The
captured flags are 1 for a full update and 16384 for a relevance check.
`VehicleRequestPacket.processServer` treats the latter specially and may
send [VehicleRemove](game-076-VehicleRemove.md) if the vehicle is out of
range. `BaseVehicle.UpdateFlags` identifies the full-update bit.

| Flags in order | M count | N count | Example |
| --- | ---: | ---: | --- |
| 1 | 3 | 1 | N6009 |
| 16384 | 370 | 1252 | N1 |
| 1, 16384 | 0 | 1 | N46333 |
| 16384, 16384 | 0 | 2 | N46428 |

**UNVERIFIED** — other masks, larger lists and whether each request
leads to a separate network response.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
