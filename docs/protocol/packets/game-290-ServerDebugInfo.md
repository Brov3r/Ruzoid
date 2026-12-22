# ServerDebugInfo

[Packet index](README.md) · Game ID 290 · `86 01 22` · **Both directions**

## Build 42.23.0 reference layout

A debugger requests loaded areas or repopulation events. The server can add an event
response for a stale epoch. The client replaces the selected diagnostic collection.

u8 kind. Client kind 1 includes an i16 repopulation epoch and kind 2 has no suffix.
Server kind 1 sends i16 cell count, rows of four i16 values (cell X, Y, population,
target) and f32 last repopulation time, then i16 area count and rows of four i16
values (X, Y, width, height). Server kind 2 sends i16 epoch and i16 event count,
then i16 X, Y and f32 world age per event. Time units are UNVERIFIED.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.ServerDebugInfo` and
ServerDebugInfo.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
