# RequestNetworkUsers

[Packet index](README.md) · Game ID 230 · `86 00 e6` · **Client → server**

## Build 42.23.0 reference layout

An administrator opens the network directory. The server checks SeeNetworkUsers and
sends [NetworkUsers](game-228-NetworkUsers.md).

No payload follows the game header.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RequestNetworkUsers` and
RequestNetworkUsersPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
