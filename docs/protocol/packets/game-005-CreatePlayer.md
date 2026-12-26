# CreatePlayer

[Packet index](README.md) · Game ID 5 · `86 00 05` · **Both directions**

Submit a survivor design and receive the player created by the server.

The client sends editor choices for an empty [profile slot](game-004-LoadPlayerProfile.md).
The server selects the spawn and starting state, saves the character and
returns a serialized player under the same ID.

## Client submission

A670 is the only client CreatePlayer in the two [no-Steam joins](README.md).
It carries one 610-byte game message in a `60` reliable ordered RakNet
record on channel zero (order index 6). B already has a living character
and sends no CreatePlayer. In A the editor precedes queue admission but
the submission comes **after** admission and the initial resource requests.

The following half-open byte ranges include the game prefix. Counts are
signed and multibyte fields use big endian. UTF values have an i16 byte
length and UTF-8 data. Do not treat the character name as the account ID.

| A670 bytes | Value |
| --- | --- |
| 0–4 | `86 00 05` and local player index 0 |
| 4–19 | UTF region name, Muldraugh, KY |
| 19–23 | i32 descriptor ID |
| 23–47 | UTF forename, surname and torso model |
| 47–51 | i32 gender (1 female, 0 male) |
| 51–68 | UTF profession resource ID `base:unemployed` |
| 68–72 | i32 extra-list presence, 0 here |
| 72–76 | i32 XP boost count, 0 here |
| 76–97 | UTF voice prefix, f32 pitch and i32 voice type |
| 97–519 | i16 worn item count 5 and five entries |
| 519–608 | HumanVisual |
| 608–610 | i16 trait count 0 |

## Nested records

The field boundaries follow `network.packets.character.CreatePlayerPacket`,
`characters.SurvivorDesc`, `characters.WornItems.WornItems`, `core.Color`,
`core.skinnedmodel.visual.HumanVisual` and `ItemVisual`. A present extra
list starts with an i32 count and contains UTF names. Each XP boost contains
a UTF perk ID and an i32 level. Traits are UTF resource IDs. Vanilla
`ResourceLocation` normalizes names to lowercase. `IsoPlayer` constrains voice
type to 0–3 and pitch to −100 through 100.

Each worn entry contains UTF body location, short item type and texture
name, f32 RGBA, i32 base texture, i32 texture choice and f32 RGBA tint.
In A the five entries start at offsets 99, 168, 258, 339 and 434.

The first HumanVisual byte selects optional RGB triples in order of hair
(4), beard (2) and skin (8). Three signed bytes for body hair, skin texture
and rot stage precede optional UTF skin texture name (64), beard model (16)
and hair model (32). Three byte-counted arrays follow for blood, dirt and
holes. Each has 18 bytes in A. A byte count of body visuals precedes the
UTF unattached hair model. A final flag byte selects natural hair (4)
and beard (2) RGB triples. A has flags `2c` and `06`, with no body visuals.

A body ItemVisual starts with flags and three UTF values (full type,
alternate model, clothing item). Optional fields in order are RGB tint (1),
byte base texture (2), byte texture choice (4), f32 hue (8) and UTF decal
(16). Six byte-counted arrays contain blood, dirt, holes and basic, denim
and leather patches. These variable sections are defined by the build's
serializer. **UNVERIFIED** on the wire are nonempty extras, boosts, traits
and body visuals, split-screen players and modded resources.

## Ownership and limits

The server resolves the submitted region and profession against its own
spawn lists, with the unemployed list as the vanilla profession fallback.
The official implementation uses tile centers (X + 0.5, Y + 0.5, Z) and
the southeast facing. A client submission contains no authority over the
account, world ID, spawn coordinates or pre-existing character.

Ruzoid accepts the primary slot and a single complete request up to 16 KiB.
Local limits are 256 bytes per string, 16 extras, 64 boosts, 32 worn items,
16 body visuals and 64 traits. These are defensive bounds. The codec checks
structure and numeric domains. The game layer remains responsible for
content rules and whether the account may create a player.

`tests/fixtures/create-player.bin` contains the sanitized A670 game body.
The descriptor ID, forename, surname, hair colors and clothing colors are
replaced without changing any lengths. No authentication data is present.

## Server reply

In no-Steam join A the client sent the 610-byte CreatePlayer request in
frame 670. The server began its reliable ordered reply in frame 672. The
complete game body has 3665 bytes. It starts with `86 00 05 00`, including
the local player index, then the serialized player fills the rest. There is
no player size or version word in this message. The client calls
`IsoPlayer.load` with world version 253.

The returning client in B did not send CreatePlayer. Its
[LoadPlayerProfile](game-004-LoadPlayerProfile.md) response contained a 3994-byte player after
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

### Editor eligibility and starting experience

The Build 42.23.0 client in `CharacterCreationProfession.lua` selects
the profession's granted traits and any additional traits granted by
chosen traits. It puts the complete list into the world's Lua traits.
`CreatePlayerPacket` writes that list in the request. The profession's
XP map goes separately through `SurvivorDesc.setProfessionSkills`.
`CharacterTraitDefinition.isFree` marks grant-only definitions. The editor
offers enabled nonzero-cost choices and removes mutually exclusive pairs.
With the defaults from `SandboxOptions` (zero CharacterFreePoints and
NegativeTraitsPenalty 1), the profession cost minus the sum of chosen
trait costs must be nonnegative. Negative costs refund points. The
three sleep traits require both SleepAllowed and SleepNeeded, which
default to false in `ServerOptions`.

Ruzoid loads the 25 professions and 97 traits from its embedded catalog.
It requires the exact granted subset, including the weight traits,
regardless of list order. It rejects duplicate, disabled, unknown,
unearned, missing or conflicting choices and overdrawn budgets before
inserting a profile. No refusal packet specific to an invalid design
has been verified, so an invalid request terminates the join. Starting
boosts must refer to one of the catalog's 35 skills. The server applies
the profession followed by each trait once, keeping the first occurrence
of each recipe. The saved XP and capped descriptor boosts are rebuilt
from these definitions, including on [profile checks](game-004-LoadPlayerProfile.md).

**UNVERIFIED** on the wire are a nonempty trait selection, custom sandbox
rules and profession-specific clothing. The editor rules above are from
the installed client. The packet fixture covers the default profession.

### Clothing and inventory

The clothing rules in `wardrobe.rs` generate short type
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
server's selection, unknown professions and ineligible traits fail closed.
The clothing asset name is
normally the short type. The belt and tube top use distinct visual names.
The dictionary may also contain `Bag_Schoolbag` for server-owned
inventory records. A client cannot select this as starter clothing.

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

### Owned clothing and later wear changes

The inventory and the worn list are independent. The former owns the
positive item instance ID, the dictionary reference and the full item
record. The latter is a byte count followed by a UTF body location and
an i16 inventory index per worn item. A672 shows the initial all-worn
case. The version-253 player loader resolves each index into the saved
inventory. Removing a garment from the worn list preserves ownership.
Removing an inventory entry also requires rebuilding the remaining
indices.

The server rejects [incompatible locations](game-017-SyncClothing.md)
in a new outfit using the dictionary locations. On startup it replays
earlier Ruzoid saves in worn-table order. A later conflicting layer
displaces an earlier one without deleting the garment. This deterministic
repair preserves the items even when their original wear times are unknown.

### Persisted hand references

`IsoGameCharacter.save` places two signed i32 indices into the root inventory
after the XP multiplier table. `IsoPlayer.save` writes two signed i16
indices into the serialized item list directly after the worn list. Each
pair is in primary, secondary order. Minus one is empty. A shared item
uses the same index twice. See [Equip](game-019-Equip.md) for the T
server's saved indices and the hand notification format.

Ruzoid serializes one root instance per group in inventory order. Both
pairs must therefore resolve to the same items. Loading rejects invalid
indices, worn items in hand and mismatched pairs. A held item is still
owned by its root inventory. When another item leaves, the remaining
indices are recomputed by instance ID. Removing the held item clears
each hand referencing it. Only an explicit later equip can restore a
reference. **UNVERIFIED** — stock client reload of the generated
nonempty pairs. [Synthetic checks](../../../crates/protocol/tests/hand_state.rs)
exercise persistence and index changes.

### Clothing changes

The local services run contains three client [timed actions](game-122-NetTimedAction.md)
at frames 608, 2575 and 3324. All three are `ISUnequipAction` requests.
The server must resolve an item ID against the authenticated player's
inventory. It cannot grant an item from a submitted appearance.

Ruzoid validates one pristine inventory record per group, with at most
32 items and unique positive IDs. Each equipped index must exist and
match the location assigned by the world definition. Two items cannot
occupy the same location. An unequipped item remains available for
later use. Only worn visuals appear in the [observer introduction](game-007-ConnectedPlayer.md#remote-survivor).
The [clothing update](game-017-SyncClothing.md) uses the full
`Base.` type, canonical body location, texture choice, base texture and
RGB bytes divided by 255, followed by alpha 1. N10124, N10126, N10140
and N14533 agree with that representation. The same server OnlineID
addresses the owner and observers.

**UNVERIFIED** — An empty ID 17 update, nonstarter item records, tailoring,
and shared locations. Persisting a transfer also requires a server-owned
destination and an atomic ownership change outside the codec.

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

For the supported unbandaged, infection-free form, `BodyDamage.save`
and `load` put the part health f32 at offset 8 within each 93-byte part.
The first part follows the asleep byte, wake-time float and 24 stat floats.
Ruzoid preserves finite percentages in [0, 100] across equipment changes.
The living primary slot must have positive overall health. In the absence
of pill damage, `BodyDamage.calculateOverallHealth` subtracts each missing
health percentage times its `BodyPartType` modifier from 100. In anatomy
order the paired hands, forearms and upper arms use 0.1, 0.2 and 0.3.
Upper torso, lower torso, head, neck and groin use 0.35, 0.4, 0.6, 0.7 and
0.4. The paired thighs, lower legs and feet use 0.3, 0.2 and 0.2.
The shared [damage reader](game-167-PlayerDamage.md#shared-survivor-record)
also supports the observed scratch, wound infection and dressing fields
and the initial [window wound](game-167-PlayerDamage.md#bare-handed-window-strike).
After an eligible limb receives a [rag dressing](game-167-PlayerDamage.md#rag-dressing)
the reader validates Doctor experience and hemophobia panic against the
selected traits and each spent bandage XP gate. This applies even after
[removal](game-167-PlayerDamage.md#uncovering-a-window-injury) shortens
the record again. The changes survive subsequent equipment changes and
reconnects. The remaining injuries, treatment
actions and live wound progression remain **UNVERIFIED** in Ruzoid saves.
See [PlayerHealth](game-169-PlayerHealth.md) for owner delivery.

The game character has empty hands (-1 twice), no initial drug effects or
reading history, no permissions or cheats and no kills. `IsoPlayer` repeats
the two hand indices as i16 after the equipment list. Nutrition begins at
800 calories, zero protein, fat and carbohydrates and 80 kg before weight
traits. Chat tags and display override are empty, RGB is white, show tag
and automatic drinking are enabled. Extra permissions and vehicle state
are absent. The mechanics map and five fitness collections are empty.
Two zero i16 counts for books and media precede the voice byte and an
empty i32-counted crafting history.

### Survival and craft history

In version 253, `IsoPlayer.save` places f64 survived game hours before
the i32 kill count and worn table. Ruzoid checks nonnegative finite
hours and keeps the kill count zero. The final field after the voice byte
is `PlayerCraftHistory.save`, an i32 number of distinct recipe keys.
Each key uses an i32 UTF-16 code unit count followed by that many
big-endian u16 units. Each value holds a positive i32 completion count
and f64 game hours at the most recent completion, bounded by the player's
survival time. Only the supported short recipe keys can enter a save.
The wire [craft update](game-028-SyncPlayerFields.md#completed-handcraft)
uses a different key encoding. New players start at zero with no entries.
The original inventory, position and unrelated settings remain subject
to the same validation on reload.

[Two standalone joins](game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
confirmed selection and restoration of the configured tile center.
The [entry request](game-006-PlayerConnect.md) supplies a slot and grid width.
The server takes the position for its [local reply](game-007-ConnectedPlayer.md) from
the stored character.

**UNVERIFIED** — subsequent simulation updates,
non-clothing starting inventory, modded characters and split-screen saves.
No capture or stored reference player is required by the serializer.

[Fixture tests](../../../crates/protocol/tests/create.rs) · [Reference joins](README.md#evidence-and-units) · [Serialized player](../../../crates/protocol/tests/character.rs)

### Server-issued carried bags

The [schoolbag record](game-125-AddInventoryItemToContainer.md#owned-schoolbags)
uses a separate container suffix. A client clothing choice cannot stand in for
that record. The inventory reader verifies the entire tree and requires one
unique positive instance ID per node. The worn and held indices address root
items only. An observer receives the bag's visual without its private contents.
The [synthetic save tests](../../../crates/protocol/tests/owned_bags.rs) cover
the server representation. Stock-client restoration remains **UNVERIFIED**.
