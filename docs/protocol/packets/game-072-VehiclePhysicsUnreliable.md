# VehiclePhysicsUnreliable

[Packet index](README.md) · Game ID 72 · `86 00 48` · **Both directions**

## Reference layout

A physics owner reports a vehicle sample. The server relays motion to relevant peers and
receivers update interpolation.

i16 vehicle, i64 simulation time in milliseconds, f32 force, XYZ position, quaternion
XYZW, XYZ velocity, engine speed and throttle. A u8 transmission ordinal precedes an i16
wheel count and four f32 values per wheel (steering, rotation, skid and suspension
length). A final f32 carries speed in km/h. The reference codec accepts at most four
wheels, matching the 27-float physics buffer. Other physical scales remain UNVERIFIED.

The server checks vehicle authorization and increasing sample time. It discards
samples at least 1000 ms from its clock. A client missing the vehicle can
request its full state.

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePhysicsUnreliable` and
`VehiclePhysicsUnreliablePacket`, with VehiclePhysicsPacket, TransmissionNumber and
VehicleInterpolationData. Multibyte fields are big-endian.

## Captured owner samples

The local 13:15:58 trip gives 698 unreliable 136-byte client samples
between frames 74 and 3500. The [shared fields and receiver behavior](game-071-VehiclePhysicsReliable.md#captured-owner-samples)
apply. `VehiclePhysicsUnreliablePacket` selects unreliable delivery
without ordering. The [fixture tests](../../../crates/protocol/tests/vehicle_motion.rs)
cover frame 74 (neutral), 665 (positive steering in second gear)
and 3452 (reverse, about −3.46 km/h) for vehicle 222. Both delivery
types carry signed speed. No packet sequence or player slot occurs
inside the game envelope. **UNVERIFIED** — relayed samples on another
client and any fixed interval between reliable and unreliable updates.

## Zero wheels

The complete trip contains 2,295 unreliable samples. 2,283 are the
136-byte form. Twelve are 72 bytes, all for vehicle 218, identified
by [frame 5842](game-069-VehicleFullUpdate.md#additional-parked-variants)
as `CarNormalBurnt`. The signed i16 at offset 66 is zero. No wheel
values follow and the signed f32 speed is at offset 68. Frame 6444
retains the same XY position and rotation as the full record. Height
is approximately 0.096. The i32 authorization mode in ID 70 is 1 at
6447 and 0 at 6572. These observations do not prove that the server
accepted each sample or that the client may change a parked vehicle.

The reader checks the length and count together. A 72-byte prefix of
a four-wheel report is invalid. No zero-wheel ID 71 was observed.

## Active driver

Four-wheel updates use the same [authority and clock checks](game-071-VehiclePhysicsReliable.md#driver-validation)
as reliable samples. `VehiclePhysicsUnreliablePacket` uses unreliable,
unordered delivery. Both IDs share a timestamp per control grant, so
reordering across them cannot undo a later accepted sample. A wheel-less
report cannot move the four-wheel CarNormal. **UNVERIFIED** — observer
interpolation during packet loss and zero-wheel authority.

The tick applies the same [swept ground checks](game-071-VehiclePhysicsReliable.md#swept-ground-checks)
from the last accepted pose even when intermediate unreliable samples
were lost. A blocked move leaves the shared timestamp unchanged.
