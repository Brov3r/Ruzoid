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

## Reference layout

The server sends a complete vehicle to a relevant client. The receiver creates or
refreshes the vehicle and applies authorization, interpolation and passenger state.

An i16 vehicle ID and f32 XYZ position precede the update. The reference subset requires
a serialized vehicle (boolean true, class byte 33), f32 offsets XY and XYZ, i32
direction, optional version-253 table, f32 height and rotation XYZW, UTF script, i32
skin and engine-running boolean. Seven i32 fields give initial and current front/rear
durability, engine loudness and quality, and key ID. The next fields are a key-spawn
byte, four booleans for headlights, creation, horn and reversing sound, and two lightbar
mode bytes. An i16 count precedes parts, limited here to 256. Each supported part has
UTF ID, created boolean, f32 update time, five absent optional fields (item, container,
table, device, light), optional door and window marked by booleans, i32 condition, f32
friction, i32 installer skill, two f32 suspension values and no entity extension. Door
data is three booleans for open, locked and broken. Window data is byte condition and
open boolean.

After parts come four key and hotwire booleans, f32 rust and HSV, i32 engine power, i16
vehicle ID, i32 mechanical ID, alarm boolean, f64 alarm time, UTF alarm sound, f64 siren
time and absent current key. An i8 blood count precedes UTF region and byte intensity
pairs. Towing presence optionally adds i32 towed ID, two UTF attachment names and f32 Z
offset. An i32 towing parent, f32 regulator speed and three history booleans precede a
one-byte empty animal block with i32 size. Authorization is i32 mode and i16 player.
Interpolation carries an i16 byte size, i64 time, twelve f32 values for XYZ, quaternion
XYZW, velocity XYZ, engine speed and throttle, an i16 wheel count (up to four here),
then four f32 values per wheel for steering, rotation, skid and suspension length. A
final byte 255 is outside the size. Only an empty passenger tail is supported. A script
defines the implicit seat count. Scripts, nonempty passenger lists and populated
component records remain UNVERIFIED. This synthetic subset does not cover the recorded
8-10 KiB vehicles.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleFullUpdate` and
`VehicleFullUpdatePacket`, with VehiclePacket, BaseVehicle.save, IsoMovingObject.save,
IsoObject.factoryVehicle, VehiclePart.save, VehicleAuthorization,
VehicleInterpolationData and VehiclePassengers. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
