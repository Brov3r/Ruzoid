# NetworkUserAction

[Packet index](README.md) · Game ID 231 · `86 00 e7` · **Client → server**

## Build 42.23.0 reference layout

An administrator requests an account change. The server checks the relevant role
capability and hierarchy, updates account or role data and may refresh
[NetworkUsers](game-228-NetworkUsers.md).

u8 command ordinal (0 add, 1 delete, 2 reset second factor, 3 reset password, 4 set
password, 5 set role), UTF username and UTF command argument. The argument can
contain sensitive authentication data.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.NetworkUserAction` and
NetworkUserActionPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
