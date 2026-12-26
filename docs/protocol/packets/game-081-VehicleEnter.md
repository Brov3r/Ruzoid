# VehicleEnter

[Packet index](README.md) · Game ID 81 · `86 00 51` · **Both directions**

## Reference layout

Both directions use 11-byte game envelopes, reliable ordered channel
zero and big-endian fields.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | World vehicle ID |
| 5 | i16 | Local player slot from the client, online ID from the server |
| 7 | i32 | Zero-based destination seat, with zero for the driver |

## Entry and correction

`ISEnterVehicle.start` calls `BaseVehicle.enter`, which checks the
installed seat and script position, binds the local passenger, disables
collision and sends 81. Completion sends [78](game-078-VehiclePassengerPosition.md).
Stopping the action can produce [82](game-082-VehicleExit.md) before
placement completes. The seat number indexes the model's passenger
array. The Build 42.23.0 catalog has up to six passengers per model.
Actual availability depends on the specific vehicle and installed parts.

During entry, `ISEnterVehicle.isPlayerNearPosition` checks that the
local player is within two tiles of either exterior script position.
`VehicleEnterPacket` and `ConnectionPlayer.parse` resolve the vehicle
and session player. Another passenger at the requested seat conflicts
with entry. `AntiCheatVehicleEnter.validate` uses seven tiles as its
upper limit. `VehicleEnterPacket.getDistance` takes the nearer of the
script's outside positions, falling back to the door area center or
vehicle center when both are missing.

The server handler enters the passenger and broadcasts the change
including the owner. A driver entering a running engine under server
control may receive vehicle authority. The client calls
`BaseVehicle.enterRSync` with the inside offset. The separate `sync`
method can send [82](game-082-VehicleExit.md) for a resolvable rejected
entry. The packet class and its `PacketSetting` define the wire form
and delivery.

## CarNormal geometry

The installed Build 42.23.0 `vehicle_car_normal`, `vehicle_car_normal_template`,
`template_passenger` and `template_door` declarations agree with the
[catalog](../../CATALOG.md). Each door's interaction area has the seat
part's name. These indices are local to `Base.CarNormal`.

| Seat | Passenger | Seat part and area | Door part |
| ---: | --- | --- | --- |
| 0 | FrontLeft | SeatFrontLeft | DoorFrontLeft |
| 1 | FrontRight | SeatFrontRight | DoorFrontRight |
| 2 | RearLeft | SeatRearLeft | DoorRearLeft |
| 3 | RearRight | SeatRearRight | DoorRearRight |

`VehicleScript.Loaded` scales measurements by 1.82. The level car's
horizontal extents are 1.619982 by 4.740008 tiles with zero horizontal
center offset. `BaseVehicle.getWorldPos`, `getForwardVector` and
`Transform.setRotation` map the physics X and Z axes onto world X and Y.
For a unit quaternion (0, y, 0, w), local forward maps to (2yw, w² − y²)
and local left to (w² − y², −2yw). The vertical world coordinate here is
floor zero. The serialized direction byte alone cannot define this basis.

The `outside` passenger position lies 1.130038 tiles sideways from center.
Its signed forward displacement is 0.220038 at the front and −0.610064 at
the rear. Left seats use positive lateral displacement and right seats
negative. The square door areas have side 0.85995 tiles and the same
forward displacement, with centers 1.239966 tiles sideways.
`BaseVehicle.isInArea` includes the lower local bounds and excludes the upper
bounds. Adjacent rows overlap slightly. The requested ordinal selects the
area to test. The actual [approach and exit](game-082-VehicleExit.md#carnormal-exit)
point is closer to the body.

`BaseVehicle.enter` initially assigns the script's exterior offset.
`enterRSync` uses the [inside position](game-078-VehiclePassengerPosition.md#carnormal-placement).
The geometry cannot establish access permission, occupancy or installation.
`isSeatInstalled` checks for the installed item. `isSeatOccupied` includes
another character or seat cargo weighing more than one quarter of capacity.
`ISVehicleMenu.onEnterAux` can queue door operations before entry.
**UNVERIFIED** — arbitrary orientations with roll or pitch, Bullet collision
response, live door animation and occupancy under concurrent changes.

## Build 42.23.0 capture

The local 13:00:53 run gives an 11-byte primary-slot request at frame
3840 and an 11-byte update to the same player at 3841, both reliable
ordered. Vehicle 254 and seat 2 are identical. In this run the local
slot and online ID both happened to be zero. The [fixture test](../../../crates/protocol/tests/vehicle_seats.rs)
uses online ID 4 in the sanitized server response to make the two
roles explicit. A [position report](game-078-VehiclePassengerPosition.md)
follows at 3848. Frames 4729 and 4731 repeat the exchange when entering
the driver's seat directly.

The typed reader accepts local slot zero or server online IDs 0–1023,
according to direction. Vehicle IDs are 0–32766 per `VehicleIDMap`.
The common seat bound is 0–5 from the catalog's largest passenger
array. The caller must enforce the narrower model, passenger ownership
and action constraints. No codec grants vehicle authority.
**UNVERIFIED** — network correction after a conflict, other local
slots and live observer playback.

## Occupied seats

`VehicleEnterPacket.parse` resolves the destination passenger before
`isConsistent` checks whether it is vacant or belongs to the requester.
For a different occupant, `sync` sends a private
[exit correction](game-082-VehicleExit.md#conflict-correction) with the
requested index. The index follows the [model declaration order](../../CATALOG.md),
independent of the shared passenger name dictionary.

Ruzoid checks slot zero, the current generation, the saved vehicle in view,
its floor and a saved seat occupied by a different active character. Both
characters must see the vehicle and each other. A player already seated
cannot enter through this path. This corrects a conflict without authorizing
entry. Empty destinations, off-screen vehicles and missing state yield no
reply. Successful entry requires installation and access data beyond the
saved occupancy. The correction on two live clients is **UNVERIFIED**.

## Live sedan entry

The independently generated CarNormal has four installed seats, empty
seat containers and unlocked doors. `ISEnterVehicle.isPlayerNearPosition`
checks distance against the named outside position. Ruzoid accepts
an introduced, stopped vehicle, a grounded primary character within
two tiles of that position and an open corresponding door. It rejects
duplicate membership across vehicles. A successful entry echoes the
change with the connection's online ID and publishes the committed
[passenger and authority update](game-070-VehicleUpdate.md). A driver
receives authority only with the engine running. Missing prerequisites
do not synthesize entry. Conflicts use the private correction above.
Occupied seats and driver grants are session state and expire on departure.
**UNVERIFIED** — stock presentation, cargo-filled seats and entry during motion.

## Exterior approach

The Build 42.23.0 `BaseVehicle.isEnterBlocked` check uses
`isExitBlocked`, which tests the segment between the seat and the adjusted
door approach, excluding the car itself. Before admitting a driver or
passenger Ruzoid checks the character's reach to the named outside point,
then tests the segment from inside to the [exit](game-082-VehicleExit.md#carnormal-exit)
against the walking surface and nearby wrecks. A blocked entrance follows
the private correction path and cannot grant a seat. A cabin switch does
not involve the exterior. **UNVERIFIED** — exact client polygon clearance
for seats near a corner, and denial of a predicted exit. Departure still
releases the seat unconditionally.
