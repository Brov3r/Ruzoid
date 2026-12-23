# PlaySound

[Packet index](README.md#two-player-observations) · Game ID 177 · `86 00 b1` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 8 | 20–27 | 3 | R | 1501 | 2330 |
| M | Server | 1 | 26 | 1 | R | 11662 | 11662 |
| N | Client | 57 | 15–34 | 13 | R | 7767 | 37994 |
| N | Server | 59 | 15–35 | 16 | R | 7769 | 37997 |
| R | Client | 1 | 27 | 1 | R | 55 | 55 |

Reference: `PacketTypes.PacketType.PlaySound` and `PlaySoundPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Play a sound attached to a player. N7767–7769 contain moving-object type byte 2, short player ID, UTF sound and flags byte 0. N29875–29877 use flag 8 followed by a material byte.

**UNVERIFIED** — Other attachments and flags. Fifteen N server envelopes starting at N29969 carry one unexplained trailing byte after zero flags.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)

S2803 and S2817 in the live Ruzoid run use the player attachment with
`WhisperHey` and `WhisperPsst`. The final byte is 2. This is the vocal
flag in `PlaySoundPacket` and consumes no material bytes. Both messages
accompany the [shout gesture](game-087-State.md#live-action-samples).
The remote audio output for this variant is **UNVERIFIED**.

Run V adds the attached inventory sounds `CloseBag` (V78),
`EquipBackpackSmall` (V96), `PutItemInBag` (V144), `OpenBag` (V156),
`ChestMetalOpen` (V224), `ChestMetalClose` (V354),
`CardboardLargeOpen` (V2262) and `CardboardClose` (V2296).
These all have flags zero. None authorizes inventory or furniture changes.
V2107 contains the vocal variant `ShoutHey` with flag 2 immediately
after a [shout noise](game-180-WorldSoundPacket.md). The server limits
shout playback independently of ordinary sound reports.
