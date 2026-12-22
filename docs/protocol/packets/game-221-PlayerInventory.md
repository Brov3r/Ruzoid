# PlayerInventory

[Packet index](README.md) · Game ID 221 · `86 00 dd` · **Both directions**

## Build 42.23.0 reference layout

An administrator inspects a survivor. The server looks up an online player or saved
slot zero by name and returns the list. The client reports it to its inventory UI.
Deeply nested row counts are UNVERIFIED because sendInventoryPutItems counts direct
children without accumulating deeper return values.

i16 target ID and UTF username. The reply repeats those fields and appends i32 row
count and two f32 weights (current and maximum). Each row contains UTF module and
type, i64 item and parent IDs (−1 for root), bool equipped, f32 uses fraction or
condition, i32 quantity, UTF category and container type and bool inventory marker.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PlayerInventory` and
PlayerInventoryPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
