# ExtraInfo

[Packet index](README.md) · Game ID 303 · `86 01 2f` · **Server → client**

## Build 42.23.0 reference layout

The server publishes a player's additional flags. The client updates its separate
extra-info state and refreshes the cheat UI.

i16 subject OnlineID, i32 active flag count and distinct u8 CheatType ordinals
(0–24) from PlayerCheats.save.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ExtraInfo` and ExtraInfoPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
