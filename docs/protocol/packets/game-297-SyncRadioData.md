# SyncRadioData

[Packet index](README.md#two-player-observations) · Game ID 297 · `86 01 29` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 115 | 24 | 1 | RO-0 | 212 | 3005 |
| M | Client | 233 | 8–40 | 3 | RO-0 | 451 | 17052 |
| M | Server | 222 | 10–42 | 3 | RO-0 | 1405 | 16742 |
| N | Client | 449 | 24–40 | 2 | RO-0 | 83 | 47949 |
| N | Server | 437 | 26–42 | 2 | RO-0 | 84 | 47951 |
| R | Client | 51 | 24 | 1 | RO-0 | 7 | 1273 |

Reference: `PacketTypes.PacketType.SyncRadioData`. Observed sizes are samples, not protocol limits.

## Voice routing list

The client sends a one-byte hear-all flag and an i32 count of **integers**.
Each route has four i32 fields for frequency, distance, X and Y in order.
The server prepends an i16 online player ID and forwards to other peers.
Both directions use reliable ordered delivery on channel 0.

| Routes | Client frame / bytes | Server frame / bytes |
| ---: | --- | --- |
| 0 | M3171 / 8 | M3180 / 10 |
| 1 | N93 / 24 | N94 / 26 |
| 2 | N83 / 40 | N84 / 42 |

`GameServer.receiveSyncRadioData` bounds the integer count and
`GameClient.receiveSyncRadioData` reads groups of four. Ruzoid checks
the entire size before reading any group. Clients cannot select the
online ID or enable privileged monitoring.

## Proximity route

The first entry in every nonempty M, N, L and R report uses frequency
0 and distance 100. Single-route client samples comprise 179 in M,
417 in N, 115 in L and 51 in R. The M and N two-route samples keep
that first entry and append another device. `VoiceManager` supplies
the current player position and configured maximum voice distance to
`VoiceManagerData.RadioData`, whose proximity form selects frequency 0.

Ruzoid can construct the single route from the server's accepted tile X
and Y and the observed distance of 100, with monitoring disabled.
This does not authorize or reproduce a client-supplied device route.
Other configured proximity distances remain **UNVERIFIED**.

**UNVERIFIED** — more than two routes or a true hear-all flag.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)

In V, nine of 102 reports differ from the most recent movement tile.
V204 reports X one tile ahead, and V1460 reports Y three tiles ahead.
Ruzoid accepts up to three tiles of skew per axis for the proximity
report, always sending the accepted simulation tile instead. A report
cannot change position, hearing range, monitoring rights or equipment.
