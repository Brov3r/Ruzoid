# TradingUIAddItem

[Packet index](README.md) · Game ID 264 · `86 01 08` · **Both directions**

## Build 42.23.0 reference layout

A participant offers an owned item. The server resolves it against the sender
inventory and active trade and forwards the offer to the other UI. The offer is not
an ownership transfer.

The [trade participants](game-262-AcceptTrading.md) precede an i32 instance ID on
the client request. The server relay instead carries an i32 byte size and one
version-253 item. See [base item fields](game-220-AddItemInInventory.md) for the
supported subset.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.TradingUIAddItem` and
TradingUIAddItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
