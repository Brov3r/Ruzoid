# EatFood

[Packet index](README.md#two-player-observations) · Game ID 90 · `86 00 5a` · **Both directions** (server → client observed)

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 140–144 | 2 | R | 28883 | 31328 |

Reference: `PacketTypes.PacketType.EatFood` and `EatFoodPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize nutrition and an item's optional eating effect. A player reference,
f32 portion and serialized food item describe the consumption.

**UNVERIFIED** — Food subclass data, portion interpretation across items and nutrition rules.

## Source-derived layout

The writer sends consumption and nutrition together. `EatFoodPacket.parse`
loads nutrition and reads an item. Both handlers call `EatOnClient`, with
an additional consistency check on the server. That method only runs an
optional food callback. It does not perform inventory consumption.
N observed only the server direction.

Fields after the three-byte envelope are big-endian.

i16 actor, f32 portion (0 inclusive to 100 exclusive in the server check), five f32 nutrition
values (calories, protein, lipids, carbohydrates and weight), then i32 item byte length and a
version-253 food record. The record starts with the [ordinary item
fields](game-220-AddItemInInventory.md), followed by f32 age and last-aged time and a food mask.
Bits 0–5 add four nutrition floats, then individual hunger, base hunger, unhappiness, boredom
and thirst floats respectively. Bit 6 adds an i32 extension mask with fields in increasing bit
order.

* Bits 0–2 add f32 heat, i32 last cooking minute and f32 cooking time. Bits 3–6 flag cooked,
  burnt, cookable and dangerous uncooked.
* Bits 7–10 add i8 detection level, i8 spice count with UTF names, i8 poison power and UTF chef.
  Bits 11–15 add two i32 spoilage ages, f32 pain reduction and i32 flu and food sickness
  changes.
* Bit 16 flags poison. Bits 17–18 add i16 poison uses and f32 freezing time. Bit 19 flags
  frozen. Bits 20–22 add f32 last frozen update, rotten time and compost time.
* Bit 23 flags microwave cooking. Bits 24–25 add f32 fatigue and endurance changes. Bit 26 adds
  i32 milk quantity and UTF type. Fertilized eggs (bit 27) are unsupported. Bit 28 adds f32
  stress change. Time scales beyond the explicit minute count are UNVERIFIED.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.EatFood`, `EatFoodPacket`,
`Nutrition.save, InventoryItem.saveWithSize, Food.save`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Consumption authority

The serialized item and client nutrition values cannot prove possession
or the consumed quantity. `IsoGameCharacter.Eat` changes the player's
nutrition and sends the six-field [stat delta](game-027-SyncPlayerStats.md)
and mask 08 [main body update](game-028-SyncPlayerFields.md). The
supported root inventory does not persist the required Food state.
Ruzoid therefore grants no consumption, nutrition or stat change from
ID 90 alone.

`IsoGameCharacter.Eat` clamps the requested portion to 0–1, adjusts for
previous consumption using base hunger divided by the remaining hunger
change when both are nonzero and clamps again. A negative hunger remainder
closer to zero than −0.01 consumes the whole portion. A thirst-only food
uses the corresponding thirst test. This fraction scales nutrition, with
burnt food contributing only one fifth. The owner receives 27, 28 and
then 90 before the food is removed or reduced. A server would need the
original Food instance, current remaining values and an authorized action
to perform those steps. The N entries are length observations. A complete
sanitized sample and the originating timed request remain **UNVERIFIED**.
