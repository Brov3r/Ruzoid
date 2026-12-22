# BanUnbanUserAction

[Packet index](README.md) · Game ID 232 · `86 00 e8` · **Client → server**

## Build 42.23.0 reference layout

An administrator requests moderation. The server checks permissions, dispatches to
the appropriate ban or kick handler and may refresh
[NetworkUsers](game-228-NetworkUsers.md).

u8 command ordinal (0 kick, 1 ban, 2 unban, 3–5 IP ban or removal, 6–7 Steam ban or
removal), UTF target and UTF argument such as a reason.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.BanUnbanUserAction` and
BanUnbanUserActionPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
