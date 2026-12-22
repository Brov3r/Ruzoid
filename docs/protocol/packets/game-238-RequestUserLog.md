# RequestUserLog

[Packet index](README.md) · Game ID 238 · `86 00 ee` · **Both directions**

## Build 42.23.0 reference layout

An authorized client requests moderation history. The server reads database logs and
available live counters. The client notifies its user-log UI.

UTF username in both directions. The reply adds i32 log count and Userlog.write rows
(UTF username, type, text, author and update time, i32 amount), then i32 counter
count and pairs of UTF anti-cheat name and i32 counter.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RequestUserLog` and
RequestUserLogPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
