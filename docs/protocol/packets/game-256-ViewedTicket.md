# ViewedTicket

[Packet index](README.md) · Game ID 256 · `86 01 00` · **Client → server**

## Build 42.23.0 reference layout

A moderator marks a ticket viewed. The server updates the stored flag by ID and
sends refreshed [tickets](game-257-ViewTickets.md).

UTF author and i32 ticket ID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ViewedTicket` and
ViewedTicketPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
