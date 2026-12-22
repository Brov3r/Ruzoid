# SyncPuddles

[Packet index](README.md#two-player-observations) · Game ID 192 · `86 00 c0` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 73 | 15 | 1 | R | 449 | 17046 |
| N | Server | 136 | 15 | 1 | R | 287 | 47898 |

Reference: `PacketTypes.PacketType.SyncPuddles` and `SyncPuddlesPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize puddles. N287 carries three f32 values for wet ground, puddle size and muddy puddles, all zero.

All 209 server records in M and N carry three positive-zero floats.
The dry-state codec checks the exact 15 bytes. This state is sent
separately from the [climate snapshot](game-191-ClimateManagerPacket.md).

`GameServer.sendInitialWorldState` sends the current values at entry.
`ClimateManager` also schedules a broadcast every 10 real seconds.
Grouping messages arriving within 200 ms of a batch's first record gives
median intervals of 9.999 s in M and 10.000 s in N. The Ruzoid services
recording only contained the two entry updates, frames 256 and 1360.
Ruzoid now sends the dry update with each ten-second clock refresh.

**UNVERIFIED** — Nonzero weather transitions and interpolation.
