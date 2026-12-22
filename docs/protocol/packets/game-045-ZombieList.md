# ZombieList

[Packet index](README.md#two-player-observations) · Game ID 45 · `86 00 2d` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 258 | 5–217 | 30 | U | 457 | 17025 |
| N | Server | 353 | 5–215 | 17 | U | 26 | 47918 |

Reference: `PacketTypes.PacketType.ZombieList` and `ZombieListPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Assign zombies to a simulation peer. An i16 count precedes that many i16 zombie IDs. The client uses the list to reconcile its simulation responsibilities and can request missing zombies with [51](game-051-ZombieRequest.md).

N4156 is empty. N107 and M7469 include a repeated ID. The codec preserves
the complete ordered list, including repetitions, without inferring
multiple entities. Ruzoid limits both list messages to 1024 IDs. This is
a local allocation limit. Only the server assignment may be empty in
the supported forms.

**UNVERIFIED** — Reassignment during packet loss and ownership expiry.
