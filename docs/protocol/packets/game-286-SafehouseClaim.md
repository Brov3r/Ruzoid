# SafehouseClaim

[Packet index](README.md) · Game ID 286 · `86 01 1e` · **Client → server**

## Build 42.23.0 reference layout

A survivor claims a building. The server resolves the square, checks eligibility,
creates the claim and chat and broadcasts
[SafehouseSync](game-288-SafehouseSync.md).

i16 local slot and UTF title through SafeHouseTitle, then three f32 tile coordinates
X, Y, Z through Square and Position.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseClaim` and
SafehouseClaimPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
