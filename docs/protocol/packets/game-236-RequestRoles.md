# RequestRoles

[Packet index](README.md) · Game ID 236 · `86 00 ec` · **Client → server**

## Build 42.23.0 reference layout

An administrator requests role definitions. The server checks RolesRead and sends
[Roles](game-235-Roles.md).

No payload follows the game header.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RequestRoles` and
RequestRolesPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
