# SafehouseAccept

[Packet index](README.md) · Game ID 280 · `86 01 18` · **Both directions**

## Build 42.23.0 reference layout

The invitee responds. The server checks the invitation, adds an accepting member,
consumes the invitation and publishes [SafehouseSync](game-288-SafehouseSync.md) and
the response. Acceptance refreshes chat membership and the client UI.

The [invite fields](game-279-SafehouseInvite.md) and bool accepted.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SafehouseAccept` and
SafehouseAcceptPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
