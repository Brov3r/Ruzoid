# SyncHandWeaponFields

[Packet index](README.md#game-packets) · Game ID 151 · `86 00 97` · **Server to client**

## Source-derived layout

The server sends weapon state. The client resolves the item and applies weapon properties.

Fields after the three-byte envelope are big-endian.

i16 actor, [container reference](game-127-ReplaceInventoryItemInContainer.md), i32 item ID, i32
ammunition count, bool round chambered, bool clip inserted, i32 spent count, bool spent round
chambered and bool jammed. Next are f32 maximum and minimum ranged distances, i32 clip size,
reload time, recoil delay, aiming time and hit chance, then f32 minimum angle, minimum damage
and maximum damage. An i8 attachment count and [ordinary item](game-220-AddItemInInventory.md)
for each attached part are followed by bool has mod data and an optional table. Internal scales
for timing, chance and angle are UNVERIFIED.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncHandWeaponFields`,
`SyncHandWeaponFieldsPacket`, `WeaponPart`, `ConnectionPlayer.set`, `KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
