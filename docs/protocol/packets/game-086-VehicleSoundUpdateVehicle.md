# VehicleSoundUpdateVehicle

[Packet index](README.md) · Game ID 86 · `86 00 56` · **Server → client**

## Reference layout

The server updates changed sound parameters. The client sound manager applies the
selected groups, including during loading.

i16 vehicle and u16 change mask. The groups in bit order are 1 UTF script name, 2 f32
XYZ, 4 u8 engine state, 8 u16 vehicle flags, 16 i16 engine speed, 32 i8 speed in km/h,
64 i8 gear, 128 i8 engine condition and quality, 256 UTF alarm sound, 512 i8 siren mode,
1024 i8 minimum skid, 2048 i8 steering and 4096 u8 road material. Packed scales remain
UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleSoundUpdateVehicle` and
`UpdateVehiclePacket`, with SharedVehicleState. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
