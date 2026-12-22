# NetworkUsers

[Packet index](README.md) · Game ID 228 · `86 00 e4` · **Server → client**

## Build 42.23.0 reference layout

After an authorized directory request the server combines account, moderation and
connection data. The client refreshes role references and the management UI. All
rows are sensitive.

The complete [roles payload](game-235-Roles.md), then i32 user count. Each
NetworkUser.send row has UTF world, username, last connection and role, u8
authentication ordinal, UTF Steam identity and display name, bool online, u8
connection ordinal, i32 warnings, suspicion points and kicks, bool whitelist
membership, UTF IP and Steam ban values and i16 ping in milliseconds.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.NetworkUsers` and
NetworkUsersPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
