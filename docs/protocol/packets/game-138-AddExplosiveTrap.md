# AddExplosiveTrap

[Packet index](README.md#game-packets) · Game ID 138 · `86 00 8a` · **Server to client**

## Source-derived layout

The server announces a trap. The client creates it on a loaded square only for a new hand
weapon, triggering immediate explosion for applicable weapons.

Fields after the three-byte envelope are big-endian.

Square coordinates and bool new item. If set, append i16 actor and an i32-sized version-253
weapon. The [ordinary item fields](game-220-AddItemInInventory.md) precede an i32 weapon mask,
in increasing bit order.

* Bits 0–4 add f32 maximum and minimum ranged distances, i32 clip size, f32 minimum and maximum
  damage. Bits 5–9 add i32 recoil delay, aiming time, reload time, hit chance and f32 minimum
  angle.
* Bit 10 adds an i8 count of attached parts serialized as ordinary items. Bits 11–12 add UTF
  fire mode and f32 cyclic rate multiplier.
* Bit 16 adds i32 explosion timer. Bits 17–18 add f32 maximum angle and blood level. Bits 19–21
  flag an inserted clip, chambered round and jam. Bit 22 adds UTF weapon sprite. Bits 23–24 add
  f32 minimum and maximum sight range. Timing and angle units are UNVERIFIED.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.AddExplosiveTrap`,
`AddExplosiveTrapPacket`, `InventoryItem.saveWithSize, HandWeapon.save`, `WeaponPart`,
`ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
