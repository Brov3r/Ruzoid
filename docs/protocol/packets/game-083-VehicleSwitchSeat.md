# VehicleSwitchSeat

[Packet index](README.md) · Game ID 83 · `86 00 53` · **Both directions**

## Reference layout

Both directions use 15-byte game envelopes, reliable ordered channel
zero and big-endian fields.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | World vehicle ID |
| 5 | i16 | Local player slot from the client, online ID from the server |
| 7 | i32 | Zero-based previous seat |
| 11 | i32 | Zero-based new seat |

## Switching and correction

`ISSwitchVehicleSeat.isValid` checks the current seat and destination
availability. Its `perform` captures the previous seat before moving
the passenger locally and calling `sendSwitchSeat`. A change requires
an occupied source seat and an available destination in that vehicle.

The Build 42.23.0 `VehicleSwitchSeatPacket` and `ConnectionPlayer`
define the fields. Delivery follows the packet class's `PacketSetting`.
Another passenger at the destination conflicts with the change.
The server handler calls `BaseVehicle.switchSeat` and broadcasts the
result. Taking the driver's seat while the engine runs under server
authority can grant control. Leaving that seat releases it.
The receiving client moves the passenger to the destination. The
separate `sync` path sends the reversed indices to correct a conflict.

## CarNormal transitions

The Build 42.23.0 passenger templates allow every directed change between
two different [CarNormal seats](game-081-VehicleEnter.md#carnormal-geometry).
`VehicleScript.Loaded` resolves these references in local passenger order.
`BaseVehicle.canSwitchSeat` tests the declared link. `switchSeat` places
the occupant directly at the destination's [inside offset](game-078-VehiclePassengerPosition.md#carnormal-placement).
No exterior door area is required for this internal transition. Installed
parts and actual occupancy are independent checks. **UNVERIFIED** — live
switching across all twelve directed pairs.

## Build 42.23.0 capture

The 13:00:53 local run contains a 15-byte reliable ordered request
in frame 3889 and matching update in frame 3891. Vehicle 254 changes
from seat 2 to the driver position 0. No second placement string
is present. The [fixture test](../../../crates/protocol/tests/vehicle_seats.rs)
keeps this order and normalizes the response online ID to 4.
The [entry bounds](game-081-VehicleEnter.md#build-42230-capture)
apply to both indices. A switch to the same seat is rejected.
**UNVERIFIED** — reversed corrections, engine authority changes
and playback for observers.

## Contested destination

`VehicleSwitchSeatPacket.parse` resolves the requested destination.
`isConsistent` fails on another occupant and `sync` addresses the
requester with source and destination interchanged. `processClient`
switches back to the original place. Ruzoid checks the requested source
against the stored occupant before sending this correction. The same
[visibility checks](game-081-VehicleEnter.md#occupied-seats) apply.
No seat, authority or engine state changes. A vacant destination still
needs installed part and access checks before a move can succeed.
The response itself remains **UNVERIFIED** in live traffic.

## Live sedan switch

Both indices must exist on this model and the requesting generation
must own the source. `ISSwitchVehicleSeat.isValid` and
`BaseVehicle.switchSeat` require an available destination. The server
checks the permitted model link, applies the new inside offset, echoes
the accepted switch and synchronizes occupancy and driver authority
with [70](game-070-VehicleUpdate.md). A veto or occupied destination
can only reverse the local prediction. Moving changes are not supported.
