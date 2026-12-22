# ReplaceInventoryItemInContainer

[Packet index](README.md#game-packets) · Game ID 127 · `86 00 7f` · **Server to client**

## Source-derived layout

The server replaces an existing instance. The client resolves the container, updates its
contents and remaps queued actions to the new item.

Fields after the three-byte envelope are big-endian.

Container reference, i32 old instance ID, bool replacement present (true), then an unframed
version-253 [ordinary item](game-220-AddItemInInventory.md). Item subclasses with additional
data are unsupported.

A container reference starts with a u8 kind. Kind 7 (inventory) uses an i16 actor. Kind 8
(carried bag) adds an i32 bag ID after that actor. Kinds 1–6 and 9 start with square
coordinates, then carry the following fields.

* 1 or 3 — i16 body or object index.
* 2 — i32 world item ID.
* 4 — i16 object index and i16 container index.
* 5 or 6 — i16 vehicle and part IDs, with an extra i32 item ID for 5.
* 9 — u8 count of extra X/Y pairs (locally limited to 127), each component an i32.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.ReplaceInventoryItemInContainer`,
`ReplaceInventoryItemInContainerPacket`, `PlayerItem.write, InventoryItem.save`,
`ContainerID.write`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
