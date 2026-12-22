# ZombieHelmetFalling

[Packet index](README.md#game-packets) · Game ID 99 · `86 00 63` · **Server to client**

## Source-derived layout

The server describes a falling head item. The client resolves a zombie or player and adjusts
equipment and the visual effect. A local player losing a matching worn item sends
[SyncClothing](game-017-SyncClothing.md). Type resolution still requires the registry.

Fields after the three-byte envelope are big-endian.

Bool zombie, i16 character OnlineID, three f32 target coordinates in tiles and an i32-sized
version-253 item. The [ordinary item fields](game-220-AddItemInInventory.md) precede a u8
clothing mask. Bit 0 adds UTF sprite. Bits 1–4 each add one f32 for dirt, blood, wetness and
last wetness update. Bit 5 adds an i8 patch count followed by patches. Each patch has byte-sized
body part, tailoring level, fabric type, scratch defense and bite defense, then bool hole and
i16 condition gain.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ZombieHelmetFalling`,
`ZombieHelmetFallingPacket`, `InventoryItem.saveWithSize, Clothing.save and ClothingPatch.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
