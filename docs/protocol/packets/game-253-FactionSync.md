# FactionSync

[Packet index](README.md#two-player-observations) · Game ID 253 · `86 00 fd` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 6 | 23–40 | 3 | R | 35975 | 37263 |

Reference: `PacketTypes.PacketType.FactionSync` and `FactionSyncPacket`. Observed sizes are samples, not protocol limits.

## Membership snapshot

`Group` writes UTF title, UTF owner and a nonnegative i16 member count,
then one UTF per member. The owner is separate from that list. A boolean
byte selects the presence of the [tag and color](game-249-FactionChangeTag.md).
UTF lengths are big-endian signed shorts counting bytes.

| Frames | Members | Tag | Envelope bytes |
| --- | ---: | --- | ---: |
| N35975–35976 | 0 | absent | 23 |
| N36505–36506 | 0 | present | 32 |
| N37262–37263 | 1 | present | 40 |

The two recipients receive the same membership state. The snapshot does
not carry invitation history. Larger member lists are **UNVERIFIED**.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)

Ruzoid sends this owner-only group state to each admitted client after
the creation transaction and on later joins. The owner separately receives
the private channel membership and activation observed in N35975. Live
reconnection ordering on Ruzoid remains **UNVERIFIED**.
