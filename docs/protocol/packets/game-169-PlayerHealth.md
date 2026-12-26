# PlayerHealth

[Packet index](README.md#two-player-observations) · Game ID 169 · `86 00 a9` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1386 | 73 | 1 | RO-14 | 461 | 17066 |
| N | Server | 2706 | 73 | 1 | RO-14 | 18 | 48004 |

Reference: `PacketTypes.PacketType.PlayerHealth` and `PlayerHealthPacket`. Observed sizes are samples, not protocol limits.

## Body part order

N18 has full health. N10152 has one changed body part. The 73 bytes
consist of the three-byte envelope, an i16 OnlineID and exactly 17
big-endian f32 percentages. There is no count or part ID.

`PlayerHealthPacket` traverses `BodyPartType` excluding its sentinel.
The sequence is left and right hand, forearm and upper arm, then upper
and lower torso, head, neck, groin, left and right upper leg, lower leg
and foot. Each pair starts on the left. The codec requires finite
percentages between 0 and 100 inclusive.

The client resolves the online player and replaces each part's health,
then recomputes overall health. The receiver sends no direct reply.
`BodyDamage.save` stores the same percentages after eight injury flags
per part in the [version-253 character](game-005-CreatePlayer.md#initial-body-and-player-state).
Ruzoid reads those values from the verified profile and sends an initial
owner snapshot on ordered channel 14 after acknowledgement of the local
[ConnectedPlayer](game-007-ConnectedPlayer.md). It accepts no client health
replacement. Every 500 ms a private [owner update](game-168-PlayerStats.md#current-owner-updates)
projects the current 17 percentages from the committed survivor record.

**UNVERIFIED** on a stock client are the timing of this standalone first
update and nonfatal part damage restored from a Ruzoid save.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
