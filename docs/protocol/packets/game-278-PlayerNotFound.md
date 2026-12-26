# PlayerNotFound

[Packet index](README.md) · Game ID 278 · `86 01 16` · **Server → client**

## Build 42.23.0 reference layout

The server reports a missing private-chat destination. ChatManager processes the
failed lookup for the named player.

UTF destination player name.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PlayerNotFound` and
GameClient.receivePlayerNotFound.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Missing recipient

ChatServer.processPlayerStartWhisperChatPacket authenticates the
initiator before looking up the destination. Its sendPlayerNotFoundMessage
writes the requested name and uses reliable unordered delivery.
ChatManager.processPlayerNotFound marks only the pending conversation
keyed by that name. Ruzoid checks exact online account names for
[274](game-274-PlayerStartPMChat.md) and returns this result only to
the requester. It never allocates a chat ID on a miss. Display aliases
and live reception of the failure are **UNVERIFIED**.
