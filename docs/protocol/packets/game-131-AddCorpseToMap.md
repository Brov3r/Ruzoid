# AddCorpseToMap

[Packet index](README.md#game-packets) · Game ID 131 · `86 00 83` · **Server to client**

## Source-derived layout

The server places a dead body. The client can defer processing for an unloaded square, resolves
the object ID and adds the body to the world.

Fields after the three-byte envelope are big-endian.

i16 corpse ID, u8 type 4, i16 character OnlineID, then square coordinates. Supported remote
human object, in order:

1. Bool serialized (true), u8 class 11, f32 offsets X/Y and position X/Y/Z, i32 direction
   ordinal, bool has object table and optional table.
2. Bool female, bool was zombie, bool animal (false), repeated i16 corpse ID and u8 type 4, bool
   network (true), i32 persistent outfit, bool has descriptor (false), u8 human visual kind 0.
3. HumanVisual with u8 flags, optional RGB triples (hair, beard, skin), three bytes for body
   hair, skin texture and rot stage, optional UTF texture, beard and hair models, then three
   byte-counted arrays for blood, dirt and holes. A byte-counted sequence of ItemVisual records,
   UTF unattached hair and a mask with optional natural hair and beard RGB follow.
4. Bool has inventory (false), f32 death and reanimation times, u8 flags (front fall and killed
   by fall), bool skeleton, f32 angle, u8 zombie rot and animal rot, UTF rotten texture and
   skeleton icon, bool crawling, bool fake dead, bool ragdoll (false).
5. Repeated i32 square X, Y, Z, i32 object index, bool special and world object flags.

The HumanVisual flags select hair (4), beard (2) and skin (8) colors, skin texture name (64),
beard model (16) and hair model (32) in that order. Natural colors use bits 4 and 2 as masks.
See [ZombieDescriptors](game-202-ZombieDescriptors.md) for the shared visual format.

Time and angle units and the other remote-object variants are UNVERIFIED.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.AddCorpseToMap`, `AddCorpseToMapPacket`,
`ObjectIDShort.save, IsoObject.writeToRemoteBuffer and factoryGetClassID, IsoMovingObject.save,
IsoDeadBody.save, HumanVisual.save`, `KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
