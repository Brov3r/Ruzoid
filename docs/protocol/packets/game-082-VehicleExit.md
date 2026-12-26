# VehicleExit

[Packet index](README.md) · Game ID 82 · `86 00 52` · **Both directions**

## Reference layout

Both directions use 11-byte game envelopes, reliable ordered channel
zero and big-endian fields.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | World vehicle ID |
| 5 | i16 | Local player slot from the client, online ID from the server |
| 7 | i32 | Zero-based source seat, with zero for the driver |

## Exit and correction

### Conflict correction

When a different active passenger owns the destination in a rejected
[81](game-081-VehicleEnter.md#occupied-seats), `VehicleEnterPacket.sync`
sends this packet to the requester only. Its i16 player field is the
requester's assigned online ID. The i32 field repeats the contested
destination. `VehicleExitPacket.processClient` invokes `exitRSync`,
which clears a locally installed passenger if present. Ruzoid keeps the
committed occupant and never broadcasts this private correction.
Successful voluntary exit and live conflict display are **UNVERIFIED**.

### Voluntary departure

`ISExitVehicle.perform` calls `BaseVehicle.exit` before setting the
outside position. The local player releases the seat, becomes
collidable and sends the previous seat index. Cancelling an unfinished
[entry](game-081-VehicleEnter.md) also calls this method.

In Build 42.23.0, `VehicleExitPacket` and `ConnectionPlayer` define
the fields. Delivery follows the packet class's `PacketSetting`.
The server handler clears the player's occupancy, releases driver
authority for seat zero and broadcasts the change. It also issues an
Equip update to nearby observers. The client calls
`BaseVehicle.exitRSync`, which finds the player's actual seat, clears
it, restores collision and applies the outside position. This form can
also correct a declined entry via `VehicleEnterPacket.sync`. An
incoming seat index alone cannot establish the previous occupancy.

## CarNormal exit

For each [CarNormal door](game-081-VehicleEnter.md#carnormal-geometry),
`ISExitVehicle.perform` and `BaseVehicle.exitRSync` clear the passenger
before applying `outside`. Once detached, `setCharacterPosition` resolves
the named door area via `areaPositionWorld4PlayerInteract`. It brings the
center 30% of the area's width toward the body. The ground target is
0.981981 tiles left or right of the center line with the same forward
coordinate as the exterior script position. `PathFindBehavior2.pathToVehicleSeat`
uses that adjusted target to approach the same door.

`BaseVehicle.isEnterBlocked` delegates to `isExitBlocked`, which tests the
line from the [inside point](game-078-VehiclePassengerPosition.md#carnormal-placement)
to that target while ignoring the host vehicle. A geometric endpoint does
not prove clearance or access. The [verified parking space](../../VEHICLES.md#muldraugh-parking-space)
only describes the static base map. **UNVERIFIED** — live collision and
safe egress around dynamic obstructions outside this subset.

## Build 42.23.0 capture

The local 13:00:53 run contains the 11-byte reliable ordered exit of
the driver from vehicle 254. The request at frame 4677 and update at
4679 both carry source seat zero after the [switch](game-083-VehicleSwitchSeat.md).
Frames 4785 and 4787 repeat the same exchange after direct driver entry.
The [fixture test](../../../crates/protocol/tests/vehicle_seats.rs)
changes only the online ID in the server copy to 4. The
[entry bounds](game-081-VehicleEnter.md#build-42230-capture) apply to
the source seat, vehicle and player identity. **UNVERIFIED** — live
exit correction on rejected entry and synchronization to a second
client including any equipment update.

## Live sedan exit

`VehicleExitPacket.processServer` releases the passenger, revokes a
departing driver's authority, includes the owner in the exit update and
refreshes equipment for nearby peers. Ruzoid checks vehicle, original
seat and generation before exit. A clear exit moves the character
to the model's door exit point. Disconnect also vacates the seat.
The car remains at its last accepted pose under server control when a
driver leaves. **UNVERIFIED** — ejection, moving exits, and collision
with objects blocking the exit. A closed-door cancellation can occur
before the initial placement.

## Obstructed exit

`BaseVehicle.isExitBlocked` checks the path between the model's inside
and exterior interaction points while excluding the occupied vehicle.
`VehicleExitPacket.processServer` releases the matching seat. On Ruzoid
both voluntary exit and disconnect still revoke ownership. The tick now
checks the segment to the model's exit with committed terrain, furniture
and other vehicles. A clear path keeps the normal projection.

A new obstacle may arrive after boarding. As a local safety policy, when
the direct exit is blocked, the tick tries other reachable model exits in
seat order. An alternate route requires a switchable vacant seat with no
blocking load and a clear path from the occupied position. No synthetic
seat switch is sent. If no path exists, retain the last inside position
on release. The prior pose cannot give authority to cross the wall.

After a changed projection a connected owner can receive a bounded
[private position correction](game-223-Teleport.md#blocked-step). There is
no correction to a departing connection. Alternate placement and the
relative arrival of the exit and correction are **UNVERIFIED** on a stock
client. Neither packet carries an alternate seat claim.
