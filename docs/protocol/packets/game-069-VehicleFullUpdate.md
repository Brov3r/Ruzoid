# VehicleFullUpdate

[Packet index](README.md#two-player-observations) · Game ID 69 · `86 00 45` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 3 | 9564 | 1 | RO-0 | 584 | 7755 |
| N | Server | 2 | 8733–9564 | 2 | RO-0 | 6021 | 46344 |

Reference: `PacketTypes.PacketType.VehicleFullUpdate` and `VehicleFullUpdatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Initialize a client vehicle. VehiclePacket carries a vehicle ID and position. The full form adds a serialized vehicle, authorization, orientation and passengers. The receiver builds the vehicle and its associations.

**UNVERIFIED** — Component save format, script dependencies and passenger variations.
