# VehicleTowingState

[Packet index](README.md#two-player-observations) · Game ID 75 · `86 00 4b` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 7 | 1 | R | 449 | 3762 |
| N | Server | 1 | 7 | 1 | R | 4127 | 4127 |

Reference: `PacketTypes.PacketType.VehicleTowingState` and `VehicleTowingStatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize towing links. An i32 count precedes short pairs linking towing and towed vehicle IDs. The client reconstructs the associations. The seven-byte forms here contain an empty list.

The zero count was checked in M449, M3762 and N4127. Each frame also
contains empty [world metadata](game-110-MetaData.md). Emit this form
only when the server has no links to declare.

**UNVERIFIED** — nonempty towing relationships.

## Initial registration

`GameServer.sendInitialWorldState` supplies the towing map independently
of the loaded vehicle count. `VehicleTowingStatePacket.write` sends the
map size and each link in towing-to-towed order. `processClient` merges
the received pairs into the client's map. A zero count adds nothing and
does not detach a previously announced pair.

On confirmed entry Ruzoid offers the captured empty form reliably once
per new viewer. The current CarNormal and stationary wrecks have no
towing relations, including when several vehicles are already loaded.
The client owes no application reply. Only an actual change to a
constraint could warrant [73](game-073-VehicleTowingAttach.md) or
[74](game-074-VehicleTowingDetach.md). All three packets are server
notifications. Client copies have no authority to alter the map.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
