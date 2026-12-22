# RemoveTicket

[Packet index](README.md) · Game ID 258 · `86 01 02` · **Client → server**

## Build 42.23.0 reference layout

A moderator requests ticket removal. The server deletes the matching record and
sends refreshed [tickets](game-257-ViewTickets.md).

i32 ticket ID.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RemoveTicket` and
RemoveTicketPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
