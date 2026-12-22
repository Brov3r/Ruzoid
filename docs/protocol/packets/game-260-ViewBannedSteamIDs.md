# ViewBannedSteamIDs

[Packet index](README.md) · Game ID 260 · `86 01 04` · **Both directions**

## Build 42.23.0 reference layout

A moderator requests banned identities. The server returns database rows to that
connection. The client displays the sensitive results.

Empty request. The server sends an i32 row count and UTF Steam ID and reason for
each row.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ViewBannedSteamIDs` and
GameClient and GameServer receiveViewBannedSteamIDs.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
