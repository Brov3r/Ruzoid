# FactionDisband

[Packet index](README.md) · Game ID 251 · `86 00 fb` · **Both directions**

## Build 42.23.0 reference layout

The owner or moderator requests dissolution. The server removes the faction and its
chat and forwards the removal. Clients remove it and refresh the UI.

UTF faction name through FactionId.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionDisband` and
FactionDisbandPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid delivery

Ruzoid accepts only the authenticated owner. Removal of the roster,
tag and name is atomic. The tick then sends the old name to everyone
who has received the group, retires outstanding invitations and revokes
each current member's [channel](game-271-PlayerLeaveChat.md). There is
no broadcast on failure. See FactionDisbandPacket.processServer,
ChatServer.removeFactionChat and ChatBase.close.

**UNVERIFIED** with a live client for this transition.
