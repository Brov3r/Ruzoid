# VehiclePassengerPosition

[Packet index](README.md) · Game ID 78 · `86 00 4e` · **Both directions**

## Reference layout

Both directions use reliable delivery without ordering. This message
changes the placement of an existing passenger in the vehicle script.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | World vehicle ID |
| 5 | i32 | Zero-based occupied seat in the vehicle script |
| 9 | i16 length, UTF-8 bytes | Script position name, in bytes |

## Passenger placement

`ISEnterVehicle.perform` sets the local position to `inside` and calls
`BaseVehicle.transmitCharacterPosition` after the [entry](game-081-VehicleEnter.md).
The vehicle and seat identify the current occupant. There is no player
ID, world coordinate or independent seat reservation in this packet.
A receiver must resolve that occupant and the vehicle model before
applying a position. A client report alone cannot prove ownership.

The Build 42.23.0 `VehiclePassengerPositionPacket` parser resolves an
occupied seat. Its server handler calls `BaseVehicle.setCharacterPosition`
and relays the update to other connections. The client handler looks
up the named script position and adjusts the passenger offset within
the vehicle. Missing positions have no effect. The field readers and
writers use big endian. Delivery follows the class's `PacketSetting`.

## CarNormal placement

The four installed seat positions follow the [model seat order](game-081-VehicleEnter.md#carnormal-geometry).
The Build 42.23.0 client resolves `inside` on the existing passenger in
`BaseVehicle.setCharacterPosition`. `getPassengerPositionWorldPos` adds the
scaled model offset, applies the vehicle rotation and uses the floor of
the vehicle's Z. The model offset is vertical only. For a level vehicle,
the horizontal offsets in tiles are as follows.

| Row | Lateral distance from center | Signed forward offset |
| --- | ---: | ---: |
| Front | 0.319956 | 0.159978 |
| Rear | 0.319956 | −0.590044 |

Use the positive lateral sign for a left seat and negative for a right seat.
The [exit target](game-082-VehicleExit.md#carnormal-exit) is distinct from this
occupied position. **UNVERIFIED** — live movement interpolation during
the change and placement in a tilted vehicle.

## Build 42.23.0 capture

The local 13:00:53 run, frame 3848, gives a 17-byte reliable client
report for vehicle 254, seat 2 and the six-byte position `inside`.
It follows the passenger receiving entry confirmation in frame
3841. Frame 4741 repeats the form at driver seat 0 after a new entry.
The [fixture test](../../../crates/protocol/tests/vehicle_seats.rs)
covers this exact client form. The reader accepts vehicle IDs 0 through
32766 and passenger indices 0 through 5, subject to the model and
occupancy checks described under [entry](game-081-VehicleEnter.md).
**UNVERIFIED** — other position strings, outbound delivery to a
second client and reordering relative to seat changes.

## Seated placement

Ruzoid accepts only `inside` after [entry](game-081-VehicleEnter.md) and
only from the generation already holding that model seat. It reprojects
the seat position and sends the same typed form to other viewers of the
vehicle on reliable delivery. `VehiclePassengerPositionPacket.processServer`
excludes the sender. A repeated placement does not reapply the action.
No placement can change the passenger list.
