# RequestTrading

[Packet index](README.md#two-player-observations) · Game ID 261 · `86 01 05` · **Client → server**

## Build 42.23.0 evidence

The three-byte header contains the marker and a big-endian game ID.
The size below includes this header and excludes RakNet framing.
S denotes the two-player Ruzoid services run.

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| S | Client | 1 | 7 | 1 | R | 2002 | 2002 |

## Request fields

`RequestTradingPacket` inherits the two references in `PlayerRequestPacket`.
Both are big-endian i16 fields. The sender at offset 3 is a
`ConnectionPlayer` expressed as local slot zero. At offset 5 the
`OnlinePlayer` destination is an online ID in 0 through 1023.
The two numbers belong to different namespaces. Resolve the sender
against its current connection before checking for self-targeting.

The client uses reliable unordered delivery. The reference handler records
the proposed pair and sends a request to the destination. The recorded
client later sent [TradingUIUpdateState](game-266-TradingUIUpdateState.md)
for the same pair. Neither message establishes consent or transfers items.

**UNVERIFIED** — server delivery, acceptance, rejection and inventory changes.
The codec covers the observed client request only.

[Sanitized fixture tests](../../../crates/protocol/tests/trading.rs)
