# ChangeSafety

[Packet index](README.md#two-player-observations) · Game ID 23 · `86 00 17` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 15 | 1 | R | 10012 | 11728 |
| N | Server | 8 | 15 | 1 | R | 10013 | 47762 |

Reference: `PacketTypes.PacketType.ChangeSafety` and `SafetyPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Change PvP safety. A short local player on input becomes an online ID on output. Two flags carry enabled and last, followed by f32 cooldown and toggle timers. N10012–10013 and N11728–11729 show the server independently updating flags and timers.

**UNVERIFIED** — Policy, combat lockouts and timer progression outside these pairs.
