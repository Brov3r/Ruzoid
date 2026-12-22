# Roles

[Packet index](README.md) · Game ID 235 · `86 00 eb` · **Server → client**

## Build 42.23.0 reference layout

The server sends the role directory after [RequestRoles](game-236-RequestRoles.md).
The client resolves defaults, refreshes connection and player roles and notifies the
UI.

i8 role count and Role.send entries. Each has UTF name and description, f32 RGBA
color, i32 hierarchy position, i8 capability count, u8 Capability ordinals (0–97)
and bool read-only. Nine UTF names follow for the banned, new, ordinary, priority,
observer, GM, overseer, moderator and administrator defaults in that order.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.Roles` and RolesPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
