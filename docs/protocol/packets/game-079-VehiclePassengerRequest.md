# VehiclePassengerRequest

[Packet index](README.md) · Game ID 79 · `86 00 4f` · **Client → server**

## Reference layout

A passenger sends loaded area information. The server resolves the vehicle and forwards
[80](game-080-VehiclePassengerResponse.md) to a different connected driver.

i32 local player slot, i32 chunk X/Y and i64 loaded mask. The mask is forwarded unchanged.

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePassengerRequest` and
`VehiclePassengerRequestPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.

## Passenger loading

`PassengerMap.updatePassenger` and `PassengerLocal.setLoaded` in the
42.23.0 client publish changes only from a local passenger with a remote
driver. The center uses the chunk map's world X and Y in eight-tile units,
shifted one chunk in the dominant velocity direction. A 7×7 neighborhood
is visited by row, X first. The decompiled expression shifts an integer
one before combining it with a long. The upper-bit behavior on the wire
is **UNVERIFIED**. Ruzoid preserves all 64 bits as supplied.

Ruzoid accepts just slot 0 from a current passenger of the introduced
CarNormal. The center must be in world bounds and within three chunks
of the car on each axis. This local limit allows a moving center.
Only the current driver receives [80](game-080-VehiclePassengerResponse.md).
The report never changes server cell readiness, vehicle ownership or
player positions. Two-client traffic remains **UNVERIFIED**.
