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

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
