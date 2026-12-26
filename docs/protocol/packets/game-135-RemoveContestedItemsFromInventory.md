# RemoveContestedItemsFromInventory

[Packet index](README.md#game-packets) · Game ID 135 · `86 00 87` · **Server to client**

## Source-derived layout

The server orders removal of contested inventory entries. The client searches the inventories of
living local players recursively and removes matching items.

Fields after the three-byte envelope are big-endian.

i16 count and one i32 instance ID per contested item. The local limit is 1–256 IDs.

Build 42.23.0 sources include `PacketTypes.PacketType.RemoveContestedItemsFromInventory`,
`RemoveContestedItemsFromInventoryPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Contested removal

`RemoveInventoryItemFromContainerPacket.processServer` is the identified
sender. It looks up each requested instance in the resolved
[126 container](game-126-RemoveInventoryItemFromContainer.md) and returns
the already missing IDs to the requester through 135. The receiving
client searches every living local player's inventory recursively.
There is no container address or revision in the correction.

Ruzoid does not admit a client 126 as a removal command. Its transactional
transfers can resolve a stale claim before moving an instance. A stale
claim alone cannot prove a predicted duplicate, and 135 could remove a
valid instance acquired later. There is no independent action or broadcast
on this path. **UNVERIFIED** — a real contested request and its correction.
