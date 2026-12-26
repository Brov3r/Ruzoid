# ChatMessageFromPlayer

[Packet index](README.md#two-player-observations) · Game ID 272 · `86 01 10` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 31–32 | 2 | R | 6342 | 6525 |
| N | Client | 3 | 25–29 | 3 | R | 4769 | 5509 |

Reference: `PacketTypes.PacketType.ChatMessageFromPlayer`. Observed sizes are samples, not protocol limits.

## Client message

The leading i32 channel ID names a channel established by
[PlayerJoinChat](game-270-PlayerJoinChat.md). `ChatBase.packMessage`
then writes author and text as UTF-8 fields with signed i16 byte counts.
The channel determines the suffix. Do not select the type from body length.

| Channel | Frames | Suffix |
| --- | --- | --- |
| Say | M6342, N4769 | none |
| General | M6525, N4929 | one false Discord-origin byte |
| Whisper | N5509 | none |

Validate membership, sender and enabled channel before dispatch. Local speech
uses horizontal Euclidean distance strictly below 30 tiles in
`RangeBasedChat` and `ChatUtility`. Shout uses 60. See
[delivery](game-273-ChatMessageToPlayer.md). Ruzoid accepts up to 2048
UTF-8 bytes per message as a local bound.

S1482 and S2803/S2817 are Say and Shout messages from the stock client.
Both have no extension. S1616 is a General message with a false origin byte.
**UNVERIFIED** — a faction transmission and radio-specific text extensions.

`FactionChat` inherits `ChatBase.packMessage` and `unpackMessage`
without a suffix. Ruzoid accepts this form only for an authenticated
author who has joined the committed group's shared channel.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
