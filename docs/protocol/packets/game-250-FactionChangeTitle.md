# FactionChangeTitle

[Packet index](README.md) · Game ID 250 · `86 00 fa` · **Both directions**

## Build 42.23.0 reference layout

The owner requests a rename. The server updates the faction and forwards the change.
Clients rename their local entry and refresh the faction UI.

UTF current faction name through FactionId and UTF new title.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionChangeTitle` and
FactionChangeTitlePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
