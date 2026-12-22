# PlayerListensChannel

[Packet index](README.md#two-player-observations) · Game ID 293 · `86 01 25` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 137 | 9 | 1 | R | 480 | 17031 |
| N | Client | 272 | 9 | 1 | R | 1057 | 46987 |

Reference: `PacketTypes.PacketType.PlayerListensChannel`. Observed sizes are samples, not protocol limits.

## Channel subscription

All nine-byte requests contain an i32 channel followed by one listen
boolean and one TV boolean. `GameServer.receivePlayerListensChannel`
passes them to the radio system. N1057 contains both variants. N has
140 radio and 132 TV subscriptions, M has 67 and 70 respectively.

**UNVERIFIED** — stopping a subscription. All observed listen flags are true.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
