# RequestMedicalCheck

[Packet index](README.md#two-player-observations) · Game ID 35 · `86 00 23` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 5 | 7 | 1 | R | 11126 | 12514 |
| N | Server | 5 | 7 | 1 | R | 11128 | 12517 |

Reference: `PacketTypes.PacketType.RequestMedicalCheck` and `RequestMedicalCheckPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Ask to examine a nearby player. Two shorts identify the requester and target. N11126–11128 use a connection-local sender on input and a server-assigned player on delivery. The receiver must consent separately.

`PlayerRequestPacket` writes ConnectionPlayer followed by OnlinePlayer.
The first short in a client request must refer to the current connection's
primary player. The server resolves this slot to an OnlineID and checks
the target's current session before sending a request. A delivery to the
requester itself is invalid.

Ruzoid keeps one outstanding invitation per subject for 30 seconds.
The [consent](game-036-AcceptMedicalCheck.md) must still identify the same
requester generation. A [decline](game-037-RejectMedicalCheck.md)
consumes only the pending invitation for that pair. A subsequent
acceptance requires a new request. A fresh request alone cannot read
health data.

**UNVERIFIED** — Live decline traffic, stock expiry and treatment permission.
