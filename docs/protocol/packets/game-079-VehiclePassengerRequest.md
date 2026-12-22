# VehiclePassengerRequest

[Packet index](README.md) · Game ID 79 · `86 00 4f` · **Client → server**

## Reference layout

A passenger sends loaded area information. The server resolves the vehicle and forwards
[80](game-080-VehiclePassengerResponse.md) to a different connected driver.

i32 local player slot, i32 chunk X/Y and i64 loaded mask. Bit mapping remains
UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePassengerRequest` and
`VehiclePassengerRequestPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
