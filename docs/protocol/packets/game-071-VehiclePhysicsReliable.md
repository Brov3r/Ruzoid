# VehiclePhysicsReliable

[Packet index](README.md) · Game ID 71 · `86 00 47` · **Both directions**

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

Build 42.23.0 sources include `PacketTypes.PacketType.VehiclePhysicsReliable` and
`VehiclePhysicsReliablePacket`, with VehiclePhysicsPacket, TransmissionNumber and
VehicleInterpolationData. Multibyte fields are big-endian.

## Captured owner samples

The local 13:15:58 trip, frames 74 through 3500 inclusive, contains 23
reliable client 71 envelopes and 698 [unreliable 72](game-072-VehiclePhysicsUnreliable.md)
envelopes. Each has 136 bytes and four wheels. Both classes use the
same writer. All offsets include the game envelope.

| Offset | Fields | Meaning |
| ---: | --- | --- |
| 3 | i16 | World vehicle ID, 0 through 32766 in VehicleIDMap |
| 5 | i64 | Physics simulation timestamp, milliseconds |
| 13 | f32 | Signed vehicle force |
| 17 | 3 f32 | World X and Y in tiles, physics height Z |
| 29 | 4 f32 | Rotation quaternion X, Y, Z, W |
| 45 | 3 f32 | Linear velocity in the physics engine's axis order |
| 57 | 2 f32 | Engine speed and throttle |
| 65 | u8 | TransmissionNumber ordinal 0 reverse, 1 neutral, 2–9 forward gears 1–8 |
| 66 | i16 | Wheel count, 4 in this typed form |
| 68 | 4 groups of 4 f32 | Per wheel, steering, rotation, skid and suspension length |
| 132 | f32 | Signed speed in km/h |

`BaseVehicle.updatePhysicsNetwork` selects the message type.
`VehiclePhysicsReliablePacket` specifies reliable delivery without
ordering. `VehiclePhysicsPacket.set/parse/write` and
`TransmissionNumber` define these fields. The server handler accepts
only the current authorized source, a newer sample for that vehicle and
an absolute difference below 1000 ms from server time. It updates
vehicle state and forwards motion to relevant peers. A receiving
client interpolates remote vehicles, ignores locally authorized ones
and requests full state for missing vehicles.

The [tests](../../../crates/protocol/tests/vehicle_motion.rs) include
vehicle 222 at frames 262 (neutral), 514 (zero speed), 860 (third
gear, about 30.78 km/h), 2985 (negative steering) and 3427 (reverse,
about −2.89 km/h). Frame 514 still has nonzero velocity components.
The typed codec checks framing, vehicle, enum, count and finite numbers.
It does not enforce session authorization, clock or gameplay policy.
**UNVERIFIED** — server-to-client captures, other wheel counts and
safe gameplay limits for the individual physics components.

## Driver validation

`VehiclePhysicsPacket.processServer` checks current authority, an
increasing simulation timestamp and a strict difference below 1,000 ms
from the server clock. Its relative send excludes the source. Ruzoid
uses its [clock origin](game-106-SyncClock.md) and the currently seated
driver generation. The same rules apply to [72](game-072-VehiclePhysicsUnreliable.md).
A validated four-wheel sample updates the ground pose, passenger
positions, visibility and the next save checkpoint. The server relays
the checked report to relevant other viewers. A dropped or denied
report cannot advance the accepted timestamp or move any occupant.

Ruzoid bounds travel using elapsed server time, limits abrupt changes
in height and rejects invalid orientation, implausible wheel data,
out-of-world positions and unsupported airborne motion. These are local
limits. Ruzoid does not run the game's physics engine. **UNVERIFIED** —
live interpolation, client clock convergence, terrain and multi-vehicle
collision response. Only the ground position and normalized heading
survive restart. Velocity, passenger and control grants do not.

## Swept ground checks

The reliable and [unreliable](game-072-VehiclePhysicsUnreliable.md#active-driver)
paths validate the same requested move before `CarMotion`. A blocked
sample cannot update the pose, spend travel credit, move a rider, advance
the sample clock or reach observers. No new reply or collision event is
inferred from a refusal. A predicted drive through a wall leaves the
server at the last accepted pose. No forced driver correction has been
verified. Client convergence after this refusal remains **UNVERIFIED**.

Build 42.23.0 `VehicleScript.Loaded` scales extents and center of mass.
`VehiclePoly.init` projects these onto the map. `BaseVehicle.isIntersectingSquare`
uses the body polygon and `IsoChunk.calcPhysics` distinguishes solid
objects, stairs, floors, closed doors, window and collision edges.
`IsoWorld` sets the corresponding collision edge on each north or west
hoppable. The driving check includes those edges even when climbable on foot.
Ruzoid tests an oriented ground rectangle against checked map surfaces,
live movable furniture and restored [wrecks](../../VEHICLES.md#static-wrecks).
The [motion policy](../../VEHICLES.md#ground-collision-checks) interpolates
between reports. Airborne motion, exact mesh contact, crash forces, damage
and stock-client recovery from a rejected report remain **UNVERIFIED**.
