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

**UNVERIFIED** — Mask combinations outside the forms below and live transfer
between two clients.

## Reference layout

The server sends changed subsystems for an existing vehicle. The client applies the
selected fields.

An i16 vehicle ID and f32 XYZ position precede the update. A u16 mask and i16 payload
size in bytes precede the selected blocks and a final 255 byte outside that size. The
supported order is mask 2 interpolation, 4 engine, 8 lights, 1024 sound, 2048 part
condition, 32 part usage, 512 doors, 64 model pairs, 8192 authorization
and 16384 passengers. Interpolation carries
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

## Periodic passenger updates

The 2026-12-26 Build 42.23.0 no-Steam loopback observation started
after admission. Frame 4 of the selected connected data contained four
30-byte updates with distinct vehicle IDs. The first is the
[passenger sample](../../../crates/protocol/tests/fixtures/vehicles/passengers.bin).
The client [68](game-068-VehicleRequest.md) in frame 3 named just two
vehicles. `VehicleManager.serverUpdate` schedules the passenger flag
independently at a one-second interval. A periodic 70 is not proof of
a response to one client's request.

| Offset | Type | Meaning |
| ---: | --- | --- |
| 3 | i16 | Current vehicle ID, index into the [client table](game-069-VehicleFullUpdate.md#client-binding) |
| 5 | 3 × f32 | World X and Y in tiles, followed by vertical physics position |
| 17 | u16 | `0x4000` selects passengers alone in this sample |
| 19 | i16 | Eight bytes of passenger data, excluding the end marker |
| 21 | 4 × i16 | One online ID per script passenger place in order, −1 for each empty place |
| 29 | u8 | End marker 255 |

`VehicleUpdatePacket.write/parse` puts passengers last, after any
authorization block. `VehiclePassengers.parse` resolves remote players
and clears vacant remote places. It leaves local prediction to the
local player. The client can request [full state](game-069-VehicleFullUpdate.md)
when the vehicle is unknown but its square is loaded. It skips the
update if neither a vehicle nor its square is available. The offline
decoder only checks the observed passenger framing and player bounds.
Selecting the right number of places still requires a trusted model.
No live passenger update is sent before full vehicle publication.

For explicitly restored zero-seat wrecks, the tick sends the captured
22-byte form on ordered channel zero one second after queuing 69 and
then at one-second intervals while the viewer remains in range. The
body repeats the ID, X, Y and physics height 0.1 of the full update,
mask 16384, size zero and marker 255. Frame 2967 matches the SUV's
position and empty table. This is a read-only projection of an existing
vehicle. Busy viewers defer refreshes. Full updates have priority within
the four-packet tick budget. A fresh 69 resets the timer. Leaving the
view, reconnecting or closing a session discards the old schedule.

Frame 2040 contained a 26-byte [two-place update](../../../crates/protocol/tests/fixtures/vehicles/passengers-two.bin)
for vehicle 242. Its payload size is four, followed by two empty places
and the same marker. Frame 2027 for that vehicle carried mask 8256
and size 15. `VehiclePartModels` writes the visible count 4 and four
part/model byte pairs (18, 0), (19, 0), (20, 0), (21, 0). The client
applies that visibility list and removes obsolete model projections.
`VehicleAuthorization` follows with server ownership (0, −1). The
[37-byte sample](../../../crates/protocol/tests/fixtures/vehicles/models-authority.bin)
verifies field order. Part names for this vehicle are **UNVERIFIED**.

## Combined updates

The second filtered stream of the same session selected non-repetitive
updates. Its frame numbers are independent. Delivery is reliable ordered
on channel 0. In each row the size excludes the last 255 marker.

| Frame | Mask | Size | State in wire order |
| ---: | ---: | ---: | --- |
| 1496 and 1512 | 512 | 10 | Door at part 21 open then closed, unlocked with intact lock |
| 1501 | 16384 | 8 | Four slots, player in seat 2 |
| 2310 | 16392 | 15 | Headlights off, brake lights off, four inactive lamps, player in seat 0 |
| 2420 | 17408 | 11 | No active sounds, both lightbar modes zero, player in seat 0 |
| 2967 | 16384 | 0 | No slots, matching the burnt SUV in the [full update](game-069-VehicleFullUpdate.md#parked-wrecks) |
| 3590 | 16384 | 12 | Six vacant slots |
| 7749 | 16896 | 18 | Open door at part 19, then four slots with player in seat 0 |
| 9675 | 384 | 7 | Absent item at part 14 and a closed window there with condition zero |

`VehiclePartDoor` writes a u8 count, u16 total length and records of
u8 part, u16 length 3, then the open, locked and broken-lock booleans
from `VehicleDoor.save`. A separate 255 ends this nested block. The
reader updates the door, damage overlay and container display. The
tested subset contains exactly one door. `VehiclePartItem` uses a
part byte, absent-item flag and 255. `VehiclePartWindow` then writes
the same part, byte condition and open flag from `VehicleWindow.save`,
and 255. This particular pair clears the installed window item.

`VehicleLights` sends a count after two flags and requests a fresh
vehicle on a lamp-count mismatch. `VehicleSounds` uses bits 1, 2, 4
and 8 for audible alarm, active alarm, horn and reverse alarm. Bit 2
adds f64 alarm start time. The two mode bytes follow. The final passenger
block is last even with other bits set. The offline reader uses the
remaining size only for the observed 0, 2, 4 or 6 slot variants. An
authoritative owner must check that shape against the vehicle script.
See the [captured update tests](../../../crates/protocol/tests/vehicle_updates.rs).
Arbitrary masks and independent server simulation of lights, sounds,
seating and part changes remain **UNVERIFIED**.

## Driving session

The 2026-12-26 Build 42.23.0 post-entry drive adds the following
reliable ordered observations. Frame numbers are local to the drive.
The server sends changes to a known vehicle. The client applies the
selected blocks in the order of `VehicleUpdatePacket.parse`. A single
mask may update several subsystems. No action reply is implied.

| Frames | Mask in hex | Selected data in wire order |
| --- | --- | --- |
| 299, 345, 384, 388, 418 | 0004 | ShuttingDown (reason 6), Idle, Starting, StartingSuccess, Running. Quality 100, loudness 72, power 4800 in all five |
| 314, 331 | 1000 | Ignition key absent then present with one 293-byte sized item |
| 246, 6451 | 0010 | Part 11 temperature and active flag, then a different update combining part 6 contentAmount and part 8 temperature |
| 272 | 0030 | Part 8 temperature before part 7 usage |
| 845 | 0c10 | Sound flags, part 19 condition 99, part 8 temperature |
| 9011 | 4010 | Part 8 temperature and two seats |
| 3086, 3119 | 6000 | LocalCollide with player then Server with −1, both with zero seats |
| 2176 | 6040 | Four model pairs, server authority and two empty seats |
| 3292 | 6200 | Open door 16, Local with player, two seats including that driver |

`VehicleProperties` (bit 4096) follows engine and precedes lights.
It reads two booleans for hotwiring and broken hotwiring, f32 regulator
speed, booleans for previous entry and a key in the ignition, i32 keys
container ID, booleans for a key on the door and a serialized key. If
present, an i32 length in bytes and that many bytes of version-253 item
data follow. A further eight f32 fields give rust, front/rear/left/right
blood intensities and HSV. An i32 skin and alarm boolean close the block.
The client reconciles key state and updates appearance. The item stays
opaque. Regulator speed units are **UNVERIFIED**.

`VehiclePartModData` (bit 16) follows conditions and precedes usage.
A u8 count and u16 size in bytes cover records of u8 part index, u16
table length and a version-253 table. The size excludes the final 255.
The client loads the indexed part table and refreshes container amounts.
The observed tables contain one or two entries with UTF keys (tag 0),
f64 values (tag 1) or an active boolean (tag 3). The tests check both
lengths independently. The reference reader accepts these observed
shapes only. No script is evaluated.

The i32 mode in `VehicleAuthorization` follows the `BaseVehicle.Authorization`
enum. Modes 0, 1 and 3 above are Server, LocalCollide and Local. Its i16
player is separate from the optional list of occupants. An assignment
to a player does not imply a passenger slot. This capture has one viewer.
What another viewer would receive remains **UNVERIFIED**.

## Local state

`VehiclePart.setCondition` bounds a part's condition to 0 through 100.
The [local vehicle index](../../VEHICLES.md) rejects saved values outside
that range. Its internal component keys are independent of runtime part
indices. No wire update can be inferred from a missing condition or
an alphabetical component list. Part bindings beyond the verified models
remain **UNVERIFIED**.

## CarNormal updates

After [full publication](game-069-VehicleFullUpdate.md), a server can
project a change or refresh all four seats on reliable ordered channel 0.
`VehiclePacket.set` uses the transform's vertical physics coordinate for
the third float. It does not encode the square floor. The
[encoder](../../../crates/protocol/src/vehicles/updates.rs) takes the
current ID and position. For each update it selects one of the following
masks from its typed fields. Payload sizes omit the outer 255.

| Mask | Bytes | Fields in transmission order | Evidence |
| --- | ---: | --- | --- |
| 0x0004 | 13 or 14 | Engine | Drive frames 299, 345, 384, 388, 418 |
| 0x0200 | 10 | One door | Frames 1496 and 1512 above |
| 0x2000 | 6 | Authority | Drive frames 153 and 209, vehicle 222 |
| 0x4000 | 8 | Four seats | Frames 4 and 1501 above |
| 0x4200 | 18 | One door, four seats | Frame 7749 above |
| 0x6000 | 14 | Authority, four seats | Drive frame 10213, vehicle 225 |
| 0x6200 | 24 | One door, authority, four seats | Drive frame 3292 has two seats and 20 bytes. The four-seat size follows from the script and the field writers |

`VehicleUpdatePacket.write/parse` processes the selected blocks in order.
The [CarNormal save](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
lists parts 19–22 as DoorFrontLeft, DoorFrontRight, DoorRearLeft and
DoorRearRight. These correspond to script seats 0–3. One door record
contributes six bytes inside the list. Its nested end marker counts
toward the outer size. The encoder projects only an installed door
with an intact, unlocked lock. Only its open bit varies. A right-door
change and the four-seat 0x6200 form remain **UNVERIFIED** on the wire.

`VehicleAuthorization` writes i32 mode then i16 player ID. The
[server](../../../crates/protocol/tests/fixtures/vehicles/control-server.bin)
pair is (0, −1). The [driver](../../../crates/protocol/tests/fixtures/vehicles/control-driver.bin)
pair is (3, online ID). `BaseVehicle.netPlayerFromServerUpdate` interprets
3 as local control only for a local player with that ID. Other clients
interpret it as remote. The [combined release](../../../crates/protocol/tests/fixtures/vehicles/control-vacant.bin)
puts (0, −1) before four vacant slots. Each occupied slot holds a
distinct online ID from 0 to 1023. A driver assignment accompanying seats
must identify seat 0 in this encoder. The caller must check existing
seat ownership for an authority-only update. No collision grant is made.

### Driver stoplights

Two four-light updates for vehicle 254 have the same header and one
different byte. Frame [1775](../../../crates/protocol/tests/fixtures/vehicles/stoplights-on.bin)
turns the switch on and frame [1780](../../../crates/protocol/tests/fixtures/vehicles/stoplights-off.bin)
turns it off. Both bodies are 29 bytes. The vehicle ID and three world
coordinates precede this block. Offsets include the game envelope.

| Offset | Encoding | Meaning |
| ---: | --- | --- |
| 17 | u16 8 | Only the lights field is present |
| 19 | u16 7 | Number of bytes before the final packet terminator |
| 21 | u8 0 | Headlights off |
| 22 | u8 1 or 0 | Stoplights on or off |
| 23 | u8 4 | Installed light count |
| 24 | Four zero bytes | Each lamp's independent active flag is false |
| 28 | ff | End of update |

`BaseVehicle.setStoplightsOn` sets mask 8 after a server-side switch
change. `VehicleLights.write/parse` processes the switches independently
of per-lamp flags. A count mismatch prompts the client to request the
vehicle again. The client checks positive battery charge when rendering
the brake lights. The flag carries no motion or engine control.

The version 253 save in [ID 69](game-069-VehicleFullUpdate.md) includes
the headlight switch and individual lamps. `BaseVehicle.save/load` and
`VehicleFullUpdatePacket` omit the separate stoplight switch. A newly
introduced vehicle already braking needs its own light update. The
[driver command](game-198-ClientCommand.md#driver-stoplights) was
recorded independently. **UNVERIFIED** — a late viewer observing this
transition on Ruzoid, active headlights and mixed lamp configurations.

### Headlights and horn

Both driver controls are requested through [ID 198](game-198-ClientCommand.md#headlight-and-horn-commands).
For mask 8 the [four-lamp layout](#driver-stoplights) carries the
headlight switch at offset 21 and the independent brake switch at 22.
`BaseVehicle.setHeadlightsOn` marks the light field on a change.
The client installation's `template_headlight` assigns the update
function to all four CarNormal lamps. `Vehicles.Update.Headlight`
sets each active flag only when the switch is on, a bulb is installed
and battery charge is positive. `VehiclePart.setLightActive` publishes
a changed lamp. The intact model therefore uses four ones for powered
headlights, even if the driver is also braking, and four zeros otherwise.
Loss of power does not clear the requested switch. A brake update
must preserve both the current headlight switch and the lamp states.

The mask 1024 sound block is independently observed in the 13:03:34
recording, with vehicle 254 and the same pose as the four-lamp samples.
Both updates are 25 bytes. The u16 mask at 17 is 0x0400 and the u16
size at 19 is 3. The flag byte at 21 is 0 in [frame 2396](../../../crates/protocol/tests/fixtures/vehicles/horn-off.bin)
and 4 in [frame 2417](../../../crates/protocol/tests/fixtures/vehicles/horn-on.bin).
Both lightbar mode bytes are zero, followed by the packet terminator
0xff. Alarm, active-alarm timestamp and reverse alarm are absent.
`VehicleSounds.parse` calls `BaseVehicle.onHornStart` or `onHornStop`
only when bit 4 changes. The vehicle script provides its own sound.
No audio or sound identifier travels here.

The [full update](game-069-VehicleFullUpdate.md#headlights-and-horn)
also includes these controls. **UNVERIFIED** — the powered all-on
mask 8 in a recording and the timing of individual lamp updates.

### Hood and trunk

An accepted [panel request](game-122-NetTimedAction.md#hood-and-trunk-requests)
can use the same door-only mask 0x0200 as a passenger door.
`VehiclePartDoor.write/parse` uses the index of the changed part in
the vehicle's part list. The [CarNormal save](game-069-VehicleFullUpdate.md#hood-and-trunk)
establishes 11 for the hood and 0 for the trunk. The ten-byte block is
u8 count 1, u16 list size 6, u8 part index, u16 door size 3, u8 open,
u8 locked 0, u8 lock broken 0, then 0xff. The packet has a separate
final 0xff. The client loads the three flags into the installed door,
triggers `OnContainerUpdate` and refreshes the vehicle damage overlay.
This update carries no inventory contents, seat or authority changes.
**UNVERIFIED** — the exact hood and trunk deltas on the wire. The
part indices and the captured passenger door layout are independent
evidence.

### Stationary wreck authority

For a checked [collision report](game-077-VehicleCollide.md#stationary-wrecks)
on an introduced wreck, the private ordered channel 0 update uses its
saved ID, X, Y and the same physics height 0.1 as the full update. Mask
0x2000 selects only the six-byte server authority pair (0, −1).
`VehicleUpdatePacket.parse` applies it through
`BaseVehicle.netPlayerFromServerUpdate`. A client predicting LocalCollide
switches to Server, clears the player ID and disables local physics in
`setNetPlayerAuthorization`. A matching Server state needs no change.
There is no position interpolation block in this mask.
**UNVERIFIED** — the particular pairing of a wreck claim with this update
on the wire. The authority pair and mask are captured independently.

### Engine fields

`VehicleEngine.parse` applies the state and then sets three i32 engine
features. State 0 means Idle, 1 Starting, 3 StartingSuccess, 5 Running
and 7 ShuttingDown with the extra reason byte 6 (TurnedOff). These
ordinals come from `BaseVehicle.engineStateTypes` and
`VehicleEngineStateChangeReason`. Quality uses the 0–100 range in
`BaseVehicle.load`. Loudness and power are nonnegative game values,
with physical units **UNVERIFIED**. The drive samples describe vehicle
222. Their feature values are not defaults for CarNormal. The encoder
does not decide ignition, fuel, timing or access.

## Engine transitions

The [driver's timed requests](game-122-NetTimedAction.md#driver-engine-requests)
complete independently of the engine transitions. With fuel,
`VehicleEngine.shutOff` selects state 7 and reason 6 for a manual
shutdown. `VehicleEngine.update` enters Idle after **more than 2000 ms**
of wall time. Without fuel the code chooses Stalling, outside the
observed shutdown form. `VehiclePartOwner.hasEnoughGasToRun` compares
remaining fuel rounded to three decimal places with zero.

On starting, `BaseVehicle.tryStartEngine` checks movement, engine part
condition, quality, ignition access, Idle state and the installed battery.
A start attempt subtracts 0.025 of full charge, clamped to 0–1.
The initial charge must exceed 0.1. On the next engine update,
`VehicleEngine.updateStarting` requires at least 0.1 left and fuel.
Even at quality 100 there can be a retry. StartingSuccess transitions
to Running after **more than 1500 ms**. The drive captured a successful
start only. Failure and retry payloads remain **UNVERIFIED**.

`BaseVehicle.onEngineStateChanged` turns off the heater on shutdown.
The local driver may remove a key depending on LeaveKeyInIgnition.
An engine state change alone does not revoke the driver's authority.
On Running, if authority belongs to the server and the driver is a
player, `authorizationServerOnSeat` assigns the driver on a standalone
vehicle with owner −1. Vehicle 222 already had driver authority at
frame 209. Its five engine updates carried mask 4 alone.

## Trunk lock

After a [trunk lock change](game-122-NetTimedAction.md#trunk-lock-requests)
the server can send an independent 32-byte door update to existing
viewers. `BaseVehicle.transmitPartDoor` selects mask 0x0200.
The [door block](#hood-and-trunk) uses part 0 from the
[CarNormal save](game-069-VehicleFullUpdate.md#trunk-lock).
`VehicleDoor.save/load` stores open, locked and broken at offsets
27–29 of this single-part envelope. The closed intact lid uses
0, the current lock bit and 0. No other mask bits change. The client
applies these values to the door independently of the timed reply.
**UNVERIFIED** — a captured mask 0x0200 with the trunk locked.

## Heater control

The 13:15:58 drive supplied two 67-byte server updates to vehicle 222.
[Frame 246](../../../crates/protocol/tests/fixtures/vehicles/trip-heater.bin)
turns the heater on and [frame 280](../../../crates/protocol/tests/fixtures/vehicles/trip-heater-off.bin)
turns it off. Both retain the neutral dial setting. These observations
are independent of the [ID 198 commands](game-198-ClientCommand.md#heater-command).

After the normal vehicle index and three position floats, mask 16
selects `VehiclePartModData`. The update length is 45. A byte count of
one and u16 size 41 precede a byte part index and u16 table size 38.
The table contains i32 count 2 followed by these entries in order.

| Key | Key encoding | Value |
| --- | --- | --- |
| `temperature` | Tag 0 and UTF | Tag 1 and f64 relative dial position |
| `active` | Tag 0 and UTF | Tag 3 and byte 0 or 1 for the power switch |

A byte 255 completes the selected block. Another byte 255 ends the
message. `VehicleUpdatePacket` and `VehiclePartModData.parse` load
the complete version-253 table at the given vehicle's part index.
The recording uses index **11**. The [published CarNormal](game-069-VehicleFullUpdate.md#heater-settings)
uses index **12** for Heater and **11** for EngineDoor. Copying that
index from another model would update the wrong object.

`ISVehicleDashboard` reads `active` and `ISVehicleACUI.setVehicle`
restores the knob from `temperature`. `BaseVehicle.onEngineStateChanged`
clears the active flag on ShuttingDown without resetting the knob.
`BaseVehicle.getInsideTemperature` reads a different component,
PassengerCompartment. Single-key temperature updates are not evidence
of heater activation. **UNVERIFIED** are a live CarNormal heater update,
nonzero dial updates and cabin heat transfer.
