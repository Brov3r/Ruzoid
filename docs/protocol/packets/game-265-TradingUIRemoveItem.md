# TradingUIRemoveItem

[Packet index](README.md) · Game ID 265 · `86 01 09` · **Both directions**

## Build 42.23.0 reference layout

A participant withdraws an offer. The server checks the trade, removes the listed
item and notifies the other UI.

The [trade participants](game-262-AcceptTrading.md) precede an i32 offered item ID
in both directions.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.TradingUIRemoveItem` and
TradingUIRemoveItemPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Offer changes

Only the offering player can withdraw an instance in that player's current
offer. The relay repeats its ID with the two current online IDs. No inventory
entry moves on withdrawal.
Every accepted change clears both seals. Deliver changes reliably in order on
channel 0 to the peer. See `PlayerRequestPacket`, `TradingManager` and
`ISTradingUI.addInventoryItemToGroup`. Live two-client delivery remains
**UNVERIFIED**. See [finalization](game-266-TradingUIUpdateState.md).
