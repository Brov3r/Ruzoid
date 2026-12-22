# VehicleUpdate

[Packet index](README.md#two-player-observations) · Game ID 70 · `86 00 46` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 915 | 28–37 | 4 | RO-0 | 539 | 17058 |
| N | Server | 2608 | 28–37 | 4 | RO-0 | 31 | 47956 |

Reference: `PacketTypes.PacketType.VehicleUpdate` and `VehicleUpdatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update an existing vehicle. Vehicle identity and position precede a short change mask and length framing. Conditional blocks include orientation, engine, properties, lights, sound and parts. The client updates the selected subsystems.

**UNVERIFIED** — All mask combinations and ownership transfer.
