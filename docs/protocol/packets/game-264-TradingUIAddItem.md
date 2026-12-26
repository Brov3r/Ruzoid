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

## Offer changes

Ruzoid accepts at most eight distinct root items per side. The local limit
bounds the eventual inventory reply batch. Validate the owned instance against
the saved inventory and exclude worn, held, bag and carton instances. Keep a
snapshot and write that exact item record for the peer. Neither the type nor
the serialized record comes from the requesting player.
Every accepted change clears both seals. Deliver changes reliably in order on
channel 0 to the peer. See `PlayerRequestPacket`, `TradingManager` and
`ISTradingUI.addInventoryItemToGroup`. Live two-client delivery remains
**UNVERIFIED**. See [finalization](game-266-TradingUIUpdateState.md).
