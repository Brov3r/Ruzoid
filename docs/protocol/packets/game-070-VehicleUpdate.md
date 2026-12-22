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

## Reference layout

The server sends changed subsystems for an existing vehicle. The client applies the
selected fields.

An i16 vehicle ID and f32 XYZ position precede the update. A u16 mask and i16 payload
size in bytes precede the selected blocks and a final 255 byte outside that size. The
supported order is mask 2 interpolation, 4 engine, 8 lights, 1024 sound, 2048 part
condition, 32 part usage, 64 model pairs and 8192 authorization. Interpolation carries
an i16 byte size, i64 time, twelve f32 values for XYZ, quaternion XYZW, velocity XYZ,
engine speed and throttle, an i16 wheel count (up to four here), then four f32 values
per wheel for steering, rotation, skid and suspension length. A final byte 255 is
outside the size. Engine uses u8 state, i32 quality, loudness and power and an extra
reason byte for states 4 or 7. Lights use two booleans (headlights and stop lights),
byte count and one boolean per lamp. Sound uses u8 flags, f64 start time if bit 2 is
set, then two lightbar mode bytes. Part lists have a byte count and i16 byte size
followed by byte part indices and i32 conditions or f32 usage fractions, then a 255
marker. Models use byte count and byte part/model pairs. Authorization carries i32 mode
and i16 player. Other masks remain UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleUpdate` and
`VehicleUpdatePacket`, with VehiclePacket and the vehicle field writers including
VehicleEngine, VehicleLights, VehicleSounds, VehiclePartCondition and
VehiclePartUsedDelta. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
