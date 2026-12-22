# InventoryRequestItem

[Packet index](README.md) · Game ID 224 · `86 00 e0` · **Client → server**

## Build 42.23.0 reference layout

A privileged caller requests a transfer. The server searches the target inventory
recursively, processes a type or specific instance, detaches equipment and sends
addition and removal updates. The name branch creates a replacement instance.

i16 target OnlineID, i16 requesting local slot, bool name selector, then UTF item
type when true or i32 item instance when false.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.InventoryRequestItem` and
InventoryRequestItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
