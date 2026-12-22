# TradingUIUpdateState

[Packet index](README.md#two-player-observations) · Game ID 266 · `86 01 0a` · **Client → server**

## Build 42.23.0 evidence

The three-byte header contains the marker and a big-endian game ID.
The size below includes this header and excludes RakNet framing.
S denotes the two-player Ruzoid services run.

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| S | Client | 1 | 8 | 1 | RO-0 | 2118 | 2118 |

## Window closure

`TradingUIUpdateStatePacket` uses the two big-endian i16 references from
[RequestTrading](game-261-RequestTrading.md) followed by a one-byte
`TradingState` ordinal. S2118 repeats the sender slot and destination
of S2002. The final byte is zero, corresponding to `WindowWasClosed`.
Delivery is reliable ordered on channel 0.

The reference handler clears a matching pending request on window closure.
Relaying the state also depends on the active trading pair and its current
state. The recorded client request alone cannot establish that a trade
was active or that either inventory changed.

**UNVERIFIED** — other state ordinals on the wire, server notifications
and completed exchanges. The decoder rejects unobserved state ordinals.

[Sanitized fixture tests](../../../crates/protocol/tests/trading.rs)
