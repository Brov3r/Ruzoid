# PlayerStartPMChat

[Packet index](README.md#two-player-observations) · Game ID 274 · `86 01 12` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 21 | 1 | R | 5503 | 5503 |

Reference: `PacketTypes.PacketType.PlayerStartPMChat`. Observed sizes are samples, not protocol limits.

## Starting a private channel

N5503 (21 bytes) contains two UTF fields in order, the initiating account
and the requested recipient. `ChatManager` uses an i16 byte length for
each UTF-8 field. Validate the first value against the sender's session.

Both clients receive [PlayerJoinChat](game-270-PlayerJoinChat.md)
and [AddChatTab](game-275-AddChatTab.md) in N5504 and N5506.
The [message](game-272-ChatMessageFromPlayer.md) follows on the assigned
private channel in N5509, with delivery in N5512.

**UNVERIFIED** — unavailable recipient and private-channel teardown.

Ruzoid answers a validated lookup miss with a private
[PlayerNotFound](game-278-PlayerNotFound.md). On a participant's
departure the remaining peer loses the channel and receives
[PlayerLeaveChat](game-271-PlayerLeaveChat.md#private-dialog-cleanup).

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
