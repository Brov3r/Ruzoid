# ItemStats

[Packet index](README.md#two-player-observations) · Game ID 136 · `86 00 88` · **Both directions** (server → client observed)

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 4 | 29 | 1 | RO-0 | 4782 | 5331 |
| N | Server | 2 | 29 | 1 | RO-0 | 9456 | 10129 |

Reference: `PacketTypes.PacketType.ItemStats` and `ItemStatsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update mutable item statistics. Container identity and item ID precede i32 condition and uses, f32 remaining fraction and conditional fluid and food state. The client applies the changes to the resolved item.

**UNVERIFIED** — Food and fluid blocks in live traffic.

## Source-derived layout

The sender reports item statistics. The receiver locates the item and applies the values. The
server also implements forwarding. The client direction is UNVERIFIED in traffic.

Fields after the three-byte envelope are big-endian.

[Container reference](game-127-ReplaceInventoryItemInContainer.md), i32 instance ID, i32
condition, i32 uses, f32 remaining fraction, bool fluid, optional
[fluid component](#fluid-component), f32 heat and bool food. If food is set,
read an i32 mask with fields in increasing bit order.

* Bits 0–3 flag frozen, tainted, cooked and burnt. Bits 4–7 add f32 cooking time, minutes to
  cook, minutes to burn and hunger change. Bit 8 adds four f32 values for calories, protein, fat
  and carbohydrates. Bit 9 adds f32 thirst change.
* Bits 10–17 add i32 flu reduction, f32 pain reduction and endurance change, i32 food sickness
  change, f32 stress, fatigue, unhappiness and boredom changes.
* Bit 18 adds i8 poison power (always written), bit 19 adds i8 detection level and bit 20 flags
  alcohol. Bit 21 adds f32 base hunger. Bits 22–23 each add an i8 count and UTF names for extra
  items and spices. Bit 24 flags a custom name. Bit 25 adds i32 fertilization time.
* UTF name and f32 actual weight finish the food block.

The final bool wet selects an optional f32 wet cooldown. Heat, weight and cooldown use
game-internal scales.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ItemStats`, `ItemStatsPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Fluid component

`ItemStatsPacket.write` and `parse` place the component directly after a
true fluid flag. The next float is heat. There is no intervening length
or version field. The reader supplies save version 253. The stock receiver
sets capacity and copies the fluid contents onto the resolved item's
existing component. Ruzoid checks framing only. These values do not
authorize a change in inventory, water supply or fuel.

`Component.save` and `load` have no base fields here. The following layout
comes from `FluidContainer.save` and `load`, `FluidInstance.save` and
`load`, `FluidType`, `FluidUtil` and `Color.saveCompactNoAlpha`. A big-endian
u16 mask controls fields in this order.

| Mask | Stored value and interpretation |
| --- | --- |
| `0x001` | f32 capacity in litres when different from the default 1.0 |
| `0x002` | Contents follow. Without this bit the container is empty. |
| `0x004` | Exactly one portion, omitting the count. Otherwise nonempty contents start with an i8 portion count. |
| `0x008`, `0x010` | Optional whitelist and blacklist. Outside this codec. |
| `0x020`, `0x040` | Input locked and player allowed to empty. No payload bytes. |
| `0x080` | Custom container name. Outside this codec. |
| `0x100` | Hidden amount. No payload bytes. |
| `0x200` | Positive f32 rain catcher setting in game units. |

Each portion starts with u8 flags. This subset accepts `01` for a built-in
fluid and `05` for a built-in fluid with a packed colour override. An i8
type follows, with Water 1, Petrol 2 and TaintedWater 4. The optional
three bytes preserve packed red, green and blue in order. A big-endian f32
amount in litres ends each portion. Preserve the order of the portions.

The [component codec](../../../crates/protocol/src/fluids.rs) requires
finite quantities, at least 0.05 L capacity, distinct supported types and
positive portions whose total fits the capacity. This restricts mixtures
to three portions even though the game supports up to eight distinct
fluids. These are local validation limits. The reference codec exposes
one validated byte slice for the entire component, separate from the
presence flag and heat.

**UNVERIFIED** — No local capture establishes a fluid-bearing 136 or 149.
The [synthetic component and envelope checks](../../../crates/protocol/tests/fluids.rs)
do not count as fixture coverage. See [fluid ownership](../../FLUIDS.md)
for the remaining gameplay requirements.
