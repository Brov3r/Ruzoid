# RolesEdit

[Packet index](README.md) · Game ID 237 · `86 00 ed` · **Client → server**

## Build 42.23.0 reference layout

The role editor asks the server to change a role, default or hierarchy position. The
server routes the selected operation to Roles.

u8 command. Add (0) and delete (1) carry a UTF name. Setup (2) carries UTF name and
description, four f32 RGBA channels, i16 capability count and UTF capability names.
Change default (3) carries UTF default ID then UTF role name. Move (4) carries i8
direction and UTF name.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RolesEdit` and RolesEditPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
