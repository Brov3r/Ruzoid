# SafehouseRelease

[Packet index](README.md) · Game ID 285 · `86 01 1d` · **Both directions**

## Build 42.23.0 reference layout

The client releases a claim. The server removes the safehouse and its chat, then
clients remove the corresponding claim after notification.

i32 safehouse ID through SafehouseID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseRelease` and
SafehouseReleasePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
