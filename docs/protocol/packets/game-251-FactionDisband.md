# FactionDisband

[Packet index](README.md) · Game ID 251 · `86 00 fb` · **Both directions**

## Build 42.23.0 reference layout

The owner or moderator requests dissolution. The server removes the faction and its
chat and forwards the removal. Clients remove it and refresh the UI.

UTF faction name through FactionId.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionDisband` and
FactionDisbandPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
