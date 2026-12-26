# VehiclePassengerResponse

[Packet index](README.md) · Game ID 80 · `86 00 50` · **Server → client**

## Reference layout

The server forwards passenger area information to a driver. The client tracks which
chunks the passenger has loaded.

i16 vehicle, i32 seat, i32 chunk X/Y and i64 loaded mask. See [passenger loading](game-079-VehiclePassengerRequest.md#passenger-loading).

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePassengerResponse` and
`VehiclePassengerResponsePacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.

Ruzoid resolves the vehicle and seat from the authenticated occupant.
It replaces the request's local slot with the signed vehicle ID and
zero-based seat ordinal and forwards the unchanged center and mask
reliably to the driver only. A stale seat or missing driver produces
no response. `VehiclePassengerResponsePacket.processClient` checks
the local driver and vehicle ID. `PassengerMap.clientReceivePacket`
updates this driver's per-seat record. `PassengerMap.isChunkLoaded`
can then block entry to a chunk inside a remote passenger's window.
No server map change follows from this report.
