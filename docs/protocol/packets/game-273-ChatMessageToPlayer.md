# ChatMessageToPlayer

[Packet index](README.md#two-player-observations) · Game ID 273 · `86 01 11` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1 | 32 | 1 | R | 6526 | 6526 |
| N | Server | 13 | 26–97 | 12 | R | 4122 | 47759 |

Reference: `PacketTypes.PacketType.ChatMessageToPlayer`. Observed sizes are samples, not protocol limits.

## Recipient message

The server uses the same i32 channel ID, UTF author and UTF text as
[the sender](game-272-ChatMessageFromPlayer.md). Each boolean occupies
one byte. The channel registry determines the extension.

| Channel | Example frames | Suffix |
| --- | --- | --- |
| General | M6526, N4930 | Discord origin false |
| Whisper | N5512 | none |
| Admin | N4122, N10015, N10135, N11731, N47759 | none |
| Server | N5829, N14329, N43055, N43489, N43787, N47394 | alert false, server author true |

`ChatBase.sendMessageToMemberConnections` excludes the sender and deduplicates
connections. N4929 and N5509 each result in one delivery to the other client.
N4769 shows no recipient delivery. Server-authored notices may target a
specific connection.

For [command replies](game-113-ReceiveCommand.md), Ruzoid uses reliable
unordered delivery to the requesting session alone. The server channel
is ID 5 in the [initial membership](game-270-PlayerJoinChat.md).
`ServerChatMessage` supplies author `Server` and sets the server-author
flag. The connection-specific `ChatServer.sendMessageToServerChat` creates
a non-alert message. The sanitized N43489 fixture verifies the framing
and both flags, with replacement author and text. Neither a user-selected
author nor raw command input enters this reply.

Ruzoid delivered Say S1482→1484, General S1616→1618 and Shout
S2803→2808 and S2817→2819 to a nearby client. All four deliveries
match the respective requests after the three-byte envelope header.
**UNVERIFIED** — alert and external-origin variants.

For faction messages, `FactionChat` uses the ordinary `ChatBase` fields
and member delivery. Ruzoid excludes the sender and addresses only
sessions joined to the same committed channel. Actual faction text
delivery on the stock client is **UNVERIFIED**.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
