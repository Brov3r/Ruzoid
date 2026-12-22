# WorldSoundPacket

[Packet index](README.md#two-player-observations) · Game ID 180 · `86 00 b4` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 63 | 39 | 1 | R | 1512 | 15434 |
| M | Server | 292 | 39 | 1 | R | 1517 | 17055 |
| N | Client | 37 | 39 | 1 | R | 14 | 30242 |
| N | Server | 393 | 39 | 1 | R | 70 | 46196 |

Reference: `PacketTypes.PacketType.WorldSoundPacket` and `WorldSoundPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Describe world noise. Five i32 fields give X, Y, Z, radius and volume. A human-stress flag precedes f32 zombie ignore distance and stress modifier, then flags for zombie source, repetition, animal stress and zombie stress, short source ID and byte character type.

`CharacterID` distinguishes the final signed short and byte pairs.
Type 0 has ID −1 and no character (N134, N205, N558, N21644). Type 1
identifies a player (N10124 and N10126). Type 2 identifies a zombie
(N14 and N70). Only the zombie source sets the zombie flag in these
recordings. Radius, volume, ignore distance and stress modifier are
nonnegative throughout M and N. The codec validates the report. The
simulation must check the sender's authority and choose the actual
noise effect independently.

All 785 M/N records leave animal stress off and zombie stress on.
Ruzoid accepts only this combination.

`WorldSoundPacket` checks ownership of a player source. It adds noise to
the world simulation before forwarding to other fully connected peers
within the sound's relevance radius. A rejected noise creates no relay.
The caller must validate the source and radius against world state before
forwarding any client fields. [PlayWorldSound](game-183-PlayWorldSound.md)
uses a separate relevance rule for audible cues.

**UNVERIFIED** — Animal sources, alternative stress flags, source lifetimes,
gameplay effects and propagation.
