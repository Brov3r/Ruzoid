# PopmanDebugCommand

[Packet index](README.md) · Game ID 289 · `86 01 21` · **Both directions**

## Build 42.23.0 reference layout

A population debugging command reaches the server directly or through a client echo.
The server passes the selected operation and cell to the population manager.

u8 operation (3 reset spawn timer, 4 clear zombies, 5 spawn now) and two i16 cell
coordinates X, Y.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PopmanDebugCommand` and
PopmanDebugCommandPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
