# WarStateSync

[Packet index](README.md) · Game ID 267 · `86 01 0b` · **Client → server**

## Build 42.23.0 reference layout

The client proposes a war transition. The server checks settings, identity, existing
war and legal transitions before updating WarManager. A claim schedules its start
after the configured delay.

i32 safehouse online ID, UTF attacker and i32 WarManager.State ordinal (0 ended, 1
started, 2 blocked, 3 refused, 4 claimed, 5 accepted, 6 canceled).

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.WarStateSync` and
WarStateSyncPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
