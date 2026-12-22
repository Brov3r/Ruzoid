# FactionStats

[Packet index](README.md) · Game ID 254 · `86 00 fe` · **Both directions**

## Build 42.23.0 reference layout

The player changes faction preferences. The server applies and relays the flags.
Clients update the player and refresh faction state.

i16 local slot in a request or OnlineID in an update, bool show tag and bool faction
PvP.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionStats` and
FactionStatsPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
