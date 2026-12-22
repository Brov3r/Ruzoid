# SyncZone

[Packet index](README.md) · Game ID 244 · `86 00 f4` · **Both directions**

## Build 42.23.0 reference layout

An ordinary update changes the matching zone timestamp on the client. The server
relays designation edits, and removal deletes the resolved zone. The client signals
designation changes.

Bool designation selector. False carries i32 tile coordinates X, Y, Z, UTF type and
i32 last-action timestamp (unit UNVERIFIED). True carries a bool add selector and
f64 zone ID. For an addition DesignationZone.save continues with i32 X, Y, Z,
height and width in tiles, UTF type and name, then i32 last seen hour.
DesignationZone.load resolves only `AnimalZone` and creates the rectangle or
changes its name and dimensions. The codec accepts dimensions within the
receiver's clamping interval of 0–200.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SyncZone` and SyncZonePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
