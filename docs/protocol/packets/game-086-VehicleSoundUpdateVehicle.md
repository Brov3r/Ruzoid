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

## Packing

Build 42.23.0 `SharedVehicleState` and `VehicleState.update` select
only groups that changed since the listener's previous state. RPM is
rounded down to a multiple of 100. Signed speed drops its fractional
km/h and uses the low byte. Gear is `TransmissionNumber.getIndex`
(−1 reverse, 0 neutral, 1–8 forward), not its enum ordinal.
`BaseVehicle.getMinWheelSkid` selects the minimum skid and
`getMaxWheelSteering` the greatest absolute steering. Both are scaled
by 100 before byte conversion. Engine ordinals match
[70](game-070-VehicleUpdate.md#engine-transitions).

Ruzoid compares only accepted states once per tick. The driver and
each other [listener](game-084-VehicleSoundAddVehicle.md#active-listeners)
have independent last-delivered states. A queue under pressure keeps
the earlier baseline. No difference means no message. The client
looks up the existing sound ID and applies the selected fields.
Exact timing and on-wire examples for 84–86 remain **UNVERIFIED**.
