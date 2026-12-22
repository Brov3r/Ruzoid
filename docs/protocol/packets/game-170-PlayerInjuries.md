# PlayerInjuries

[Packet index](README.md#two-player-observations) · Game ID 170 · `86 00 aa` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 370 | 25 | 1 | RO-9 | 459 | 17058 |
| N | Server | 683 | 25 | 1 | RO-9 | 31 | 47956 |

Reference: `PacketTypes.PacketType.PlayerInjuries` and `PlayerInjuriesPacket`. Observed sizes are samples, not protocol limits.

## Movement modifiers

The 25-byte records in N31 and M459 consist of the three-byte envelope,
an i16 OnlineID and five big-endian f32 values for IdleSpeed, StrafeSpeed,
WalkInjury, walk speed and run speed. They carry movement modifiers.
[PlayerHealth](game-169-PlayerHealth.md) carries the individual part
percentages. WalkInjury is zero throughout both recordings. Its impact on
simulation remains **UNVERIFIED**.

In addition to [owner synchronization](game-168-PlayerStats.md#reference-synchronization-cadence),
the reference server sends this packet to an arriving observer for an
existing live player. M3756 introduces the remote survivor, M3758 carries
[State](game-087-State.md) and M3759 carries the movement modifiers on
ordered channel 9. `PlayerDataRequestPacket.processServer` also sends
these fields after an authorized appearance refresh. Ordering across
these channels can differ on delivery.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
