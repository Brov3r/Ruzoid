# FactionRemoveMember

[Packet index](README.md) · Game ID 247 · `86 00 f7` · **Client → server**

## Build 42.23.0 reference layout

A member, owner or moderator requests removal of a non-owner. The server changes
membership, broadcasts [FactionSync](game-253-FactionSync.md) and updates chat
membership.

UTF faction name and UTF member username through FactionPlayer and FactionId.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionRemoveMember` and
FactionRemoveMemberPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid delivery

Ruzoid accepts the named member's own request or the authenticated
owner's request, including removal of an offline member. The owner
cannot leave this way. The directory reserves the group through the
SQLite result. A successful change publishes the revised [roster](game-253-FactionSync.md)
and revokes [chat access](game-271-PlayerLeaveChat.md) for the removed
account. Failed writes and vetoes publish neither update. This follows
FactionRemoveMemberPacket.processServer and ChatServer.syncFactionChatMembers.

**UNVERIFIED** with a live client for this transition.
