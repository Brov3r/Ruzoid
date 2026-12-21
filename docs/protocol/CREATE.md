# New-character request in Build 42.23.0

A670 is the only client CreatePlayer in the two [no-Steam joins](RAKNET.md).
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
