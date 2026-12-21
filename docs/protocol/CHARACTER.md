# New character serialization in Build 42.23.0

## Evidence

In no-Steam join A the client sent the 610-byte CreatePlayer request in
frame 670. The server began its reliable ordered reply in frame 672. The
complete game body has 3665 bytes. It starts with `86 00 05 00`, including
the local player index, then the serialized player fills the rest. There is
no player size or version word in this message. The client calls
`IsoPlayer.load` with world version 253.

The returning client in B did not send CreatePlayer. Its
[LoadPlayerProfile](PROFILE.md) response contained a 3994-byte player after
the separate profile header. This is the same serializer, even though
position, direction and inventory state can change. In particular, B has
the same initial descriptor identity, profession and visual data. A server
must retain the actual serialized length for each character.

`CreatePlayerPacket.processServer` obtains a spawn tile for the region and
profession, centers X and Y on the tile, leaves the floor unchanged, faces
southeast and initializes traits before saving. `ServerPlayerDB` writes the
player under the authenticated account. The separate CreatePlayer response
uses the same `IsoPlayer.save` entry point.

## Offsets in A672

Offsets are decimal, half-open, relative to the first byte **after** the
four-byte game header. Multi-byte numbers use big endian. UTF is a
nonnegative signed 16-bit byte count followed by UTF-8 bytes.

| Bytes | Content |
| --- | --- |
| 0–28 | Serialize and class bytes 1, 1, two zero f32 offsets, f32 X/Y/Z, i32 direction 5, no moving-object table, descriptor present |
| 28–133 | SurvivorDesc including two physical skill boosts of 3 |
| 133–222 | HumanVisual, identical to the validated input in A670 |
| 222–856 | ItemContainer, seven single-item groups in A |
| 856–962 | Looted flag, i32 capacity 50, asleep flag, f32 wake time -1, 24 ordered f32 stats |
| 962–2543 | 17 healthy body parts, 93 bytes each |
| 2543–2582 | Global health and a present thermoregulator |
| 2582–3302 | Nine thermal floats, i32 node count 17 and 17 indexed thermal records |
| 3302–3384 | Traits, experience, levels, perk maps and multiplier count |
| 3384–3488 | Held item indices, effects, reading and recipe history, timers, permissions and player cheats |
| 3488–3501 | f64 hours survived, i32 zombie kills, byte worn count 5 |
| 3501–3575 | Equipped UTF body locations and i16 inventory indices |
| 3575–3661 | Hands, survivors killed, nutrition, chat and vehicle flags, fitness, media, voice and craft history |

The descriptor contains identity, names, torso, gender, profession,
extras, an i32-counted map of UTF perk IDs and i32 boosts, then voice
prefix, pitch and type. Fresh characters start with Strength and Fitness
at level 5. The descriptor caps boosts at 3. The experience map stores
37500 as f32 for each physical perk at level 5. `PerkFactory` gives the
cumulative XP for each level including the factor of 1.5. The trait list
uses an i32 count and UTF registry names in the save, unlike the request.
The XP block then contains f32 total XP, i32 level and previous level, two
i32-counted maps for perk XP and levels, and an empty multiplier map.

Ruzoid computes profession and trait effects from trusted definitions.
Descriptor boost claims do not grant skills. The physical baseline gains
the skill adjustments before clamping each level to 0–10. Initial recipes
come from the profession and the selected traits. The build's weight traits
adjust an otherwise healthy character to 50, 60, 70, 95 or 105 kg.
The stock source paths for these rules are `IsoGameCharacter.applyTraits`,
`Nutrition.applyWeightFromTraits` and the two `apply*Recipes` methods.
Full editor rules for incompatible traits, point costs and clothing
eligibility by profession remain **UNVERIFIED**.

### Clothing and inventory

The standalone server currently authorizes only `base:unemployed` without
selected traits. The clothing rules in `wardrobe.rs` generate short type
names from the supported families and their variants. They also produce
the corresponding asset and body location. Walking these rules in order
assigns IDs once per server startup. New variants must be appended after
all earlier groups. A saved clothing record
refers to its zero-based position in this list, independent of the IDs
in the two original reference worlds. Do not mix saves with a different
registry. The first five Ruzoid IDs correspond to the belt, polo shirt,
long socks, trainers and long skirt from A670, in that order.

The 43 generated short types match the distinct types in the default
male and female editor options of the stock 42.23.0 client. A separate
read-only check confirmed the body location and visual name of every
type. The running server uses only its Rust rules. Clothing outside the
server's selection, unknown
professions and selected traits fail closed. The clothing asset name is
normally the short type. The belt and tube top use distinct visual names.

The two network stages impose an ordering constraint. `ConnectionDetails`
assigns the IDs before the editor opens. `WornItems.save` later sends
short type names, body locations and visual parameters. `InventoryItem.loadItem`
reads a short ID before loading any visual fields. It skips an unknown
item. An editor request therefore cannot introduce a new ID into the
already transmitted dictionary. No live update packet has been verified.
Random item instance IDs and per-character tint and texture choices are
independent of this shared type mapping.

**UNVERIFIED** — live behavior of all possible combinations and further professions.

`WornItems.load` receives an equipment list describing the character
editor choices. `ItemContainer.save` and `CompressIdenticalItems` instead
store an inventory. It starts with UTF `none`, explored byte 1 and an i16
group count. Each distinct garment has i32 multiplicity 1, i32 record size
and an item record. A separate list near the end of the player points back
to inventory indices. In A the requested `base:skirt` item Skirt_Long
became `base:longskirt` in the saved player, the location from its script.

* `InventoryItem` has an i16 dictionary ID, byte ff, i32 unique item ID,
  byte 48 hex for a visual and extended flags, then `ItemVisual`.
* In A each visual has flags 0b hex (RGB tint, base texture and hue),
  UTF Base-qualified item name, empty alternate model, UTF clothing asset
  name from the item definition, RGB bytes, signed base texture byte, zero
  f32 hue and six empty byte-counted damage and repair arrays. A chosen
  texture adds flag 04 and its signed byte after the base texture.
* The extended i32 mask 02002000 hex marks initialization and a zero
  wet cooldown. The Clothing byte 10 hex introduces the f32 wetness
  update time 2.0. A also has an ID card and key ring produced by the
  official new-game hooks. Ruzoid omits those optional items.

### Initial body and player state

`CharacterStat.ORDERED_STATS` has 24 entries. Endurance, morale and sanity
start at 1, temperature at 37. The rest are zero. `BodyDamage` stores
eight zero injury flags per part, f32 health 100, a zero infection flag,
seven zero injury timers and levels, glass/bandage-XP/stitch flags 0/1/0,
zero stitch time, two enabled XP flags, zero fracture time, no splint or
bullet, zero burn time, no wash requested, zero previous wash time, two
empty UTF strings and six zero treatment fields. Global cold and infection
state has -1 for the sneeze counter, infection time and mortality duration.
Thermal nodes use i32 index, f32 body and skin temperatures 37 and 33
and seven zero f32 fields.

The game character has empty hands (-1 twice), no initial drug effects or
reading history, no permissions or cheats and no kills. `IsoPlayer` repeats
the two hand indices as i16 after the equipment list. Nutrition begins at
800 calories, zero protein, fat and carbohydrates and 80 kg before weight
traits. Chat tags and display override are empty, RGB is white, show tag
and automatic drinking are enabled. Extra permissions and vehicle state
are absent. The mechanics map and five fitness collections are empty.
Two zero i16 counts for books and media precede the voice byte and an
empty i32-counted crafting history.

[Two standalone joins](PROFILE.md#standalone-rust-verification-on-2026-12-22)
confirmed selection and restoration of the configured tile center.

**UNVERIFIED** — subsequent simulation updates,
non-clothing starting inventory, modded characters and split-screen saves.
No capture or stored reference player is required by the serializer.
