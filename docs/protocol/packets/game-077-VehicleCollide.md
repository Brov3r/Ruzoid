# VehicleCollide

[Packet index](README.md) · Game ID 77 · `86 00 4d` · **Client → server**

## Reference layout

The client reports when it needs temporary simulation authority over a
colliding vehicle and when that authority can end. A nearby vehicle under
server authority can trigger a request from a local driver. The release
path uses the target vehicle's driver, which may be absent. The local
simulation checks for more than 1000 ms since the last relevant motion
or trailer attachment update.

| Wire type | Meaning |
| --- | --- |
| i16 | Vehicle ID, in the client map range 0–32,766 |
| i16 | Player online ID 0–1023, or −1 on release without a driver |
| u8 | Boolean, 1 to request collision authority or 0 to release it |

All multibyte values are big-endian. The server resolves the vehicle and
ignores this change if its authority is already Local. Otherwise a request
selects LocalCollide. Release without a driver returns authority to Server,
and release with a driver selects Local. The same change can affect a
linked vehicle. See the [authority modes](game-069-VehicleFullUpdate.md#client-binding).
There is no direct acknowledgement in the packet handler. The structural
reader never changes authority and does not authenticate the reported ID.

## Evidence

The first 3500 frames of the Build 42.23.0 trip included 25 eight-byte
client messages. Twenty-four had −1 and false, including
[frame 3072](../../../crates/protocol/tests/fixtures/vehicles/link-release.bin).
[Frame 3078](../../../crates/protocol/tests/fixtures/vehicles/link-collide.bin)
had 0 and true. Both sanitized examples use vehicle 2 from the towing pair.
The absent-driver sentinel is distinct from online ID zero.

Sources include `PacketTypes.PacketType.VehicleCollide`,
`WorldSimulation`, `VehicleCollidePacket.write/processServer`, `OnlinePlayer.set`,
`Player.isInvalidOnlineId`, `VehicleIDMap` and `BaseVehicle.authorizationServerCollide`.
Release with a named driver and resulting changes to the linked vehicle
remain **UNVERIFIED** on the wire.

## Stationary wrecks

`WorldSimulation` checks that the current player controls the driving
vehicle, that both vehicles report collision and that the other vehicle
is under server authority. `IsoMovingObject.DistTo` calls the four-argument
`IsoUtils.DistanceManhatten`. The sum of the absolute X and Y differences
must be strictly below 16 tiles. After sending a claim, the client calls
`BaseVehicle.authorizationClientCollide` immediately. It can therefore
predict LocalCollide before receiving any server state.

Ruzoid does not simulate displaced wrecks. For a registered, visible wreck
already introduced to the current sedan driver, the tick can restate
[server authority](game-070-VehicleUpdate.md#stationary-wreck-authority)
privately. The owner checks the session generation, character, OnlineID,
current physics control, floor and center distance for both forms. Only
the driver's own ID with true or the unoccupied target's −1 with false
is accepted. A separate budget allows eight reports per second per viewer.
An unknown target, another occupant, a distant or unintroduced wreck,
the driving vehicle itself or a stale session receives no correction.
No request grants control, moves a wreck, records damage or creates a
constraint. No action event runs for this read-only projection.

**UNVERIFIED** — the stock client receiving this correction from Ruzoid,
its final render position after prediction and any moving collision target.
The stock handler can grant temporary control. The private correction
is Ruzoid's policy for immovable wrecks.
