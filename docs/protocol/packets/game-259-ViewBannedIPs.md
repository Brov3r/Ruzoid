# ViewBannedIPs

[Packet index](README.md) · Game ID 259 · `86 01 03` · **Both directions**

## Build 42.23.0 reference layout

A moderator requests banned addresses. The server returns database rows to that
connection. The client displays the sensitive results.

Empty request. The server sends an i32 row count and UTF username, IP and reason for
each row.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ViewBannedIPs` and GameClient and
GameServer receiveViewBannedIPs.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
