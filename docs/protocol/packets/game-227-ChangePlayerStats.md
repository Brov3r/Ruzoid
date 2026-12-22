# ChangePlayerStats

[Packet index](README.md) · Game ID 227 · `86 00 e3` · **Both directions**

## Build 42.23.0 reference layout

The editor submits a player update. The server checks capability and role rank,
applies permitted changes and forwards them. The client updates the descriptor and
scoreboard.

i16 target OnlineID, UTF display name, forename, surname, profession resource and
tag prefix, u8 flags (bits 0–2 for general chat mute, show tag and faction PvP), i32
packed ABGR tag color.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ChangePlayerStats` and
ChangePlayerStatsPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
