# SafehouseSync

[Packet index](README.md) · Game ID 288 · `86 01 20` · **Server → client**

## Build 42.23.0 reference layout

The server republishes a safehouse. The client creates or finds it by geometry and
updates owner, title, membership, hit points and respawn preferences before
notifying the UI.

Group fields are UTF title and owner, i16 member count and UTF usernames. Five i32
fields follow for X, Y, width and height in tiles and hit points. An i16 count
precedes the UTF respawn usernames.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseSync` and
SafehouseSyncPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
