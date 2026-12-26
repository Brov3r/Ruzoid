# SyncCustomLightSettings

[Packet index](README.md#two-player-observations) · Game ID 214 · `86 00 d6` · **Both directions in source, server → client in N**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 2 | 40 | 1 | R | 15678 | 15679 |

Reference: `PacketTypes.PacketType.SyncCustomLightSettings` and `SyncCustomLightSettingsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Update custom lighting settings. An object locator is followed by active, modifiable, battery use, battery presence and bulb presence flags. An optional UTF bulb type precedes power, delta and RGB floats.

N15678 and N15679 contain NetObject kind 1 with an i16 object index,
i32 X and Y and signed byte Z. The fifth boolean is false, so there is
no bulb name. The five following f32 fields all fall within 0 through 1.

## Independent table lamps

`SyncCustomLightSettingsPacket.setData/write` projects the current switch.
The byte following the four operating flags is one for an installed bulb.
It precedes an i16 byte count and UTF-8 full type. For `Base.LightBulb`
the type is 14 bytes and the complete message is 56 bytes. Power is the
battery charge fraction and delta is the fraction consumed per active
game minute. The three color channels are normalized to 0 through 1.
The receiver resolves the current square object, ignores non-switches,
sets activation, switches the source, then assigns its settings and color.

`CellLoader` creates an `IsoLightSwitch` with a separate primary source for
a light-bearing sprite. Its constructor enables the switch, takes RGB
from the sprite divided by 255, makes a moveable fixture modifiable and
installs `Base.LightBulb`. This form uses no battery, has no battery
installed, charge zero and delta 0.00025. Active is the switch state.
`shouldShowOnOverlay` checks actual electricity separately.

Offline verification used client Build 42.23.0, Steam build 27379912,
the Muldraugh map cell headers and matching lotpacks. These four
ground-level stacks have a solid floor, wall, attached wall overlays,
one dresser or side table and a final independent lamp. Overlays
attach to the wall in `CellLoader`. The embedded storage index confirms
the supporting object at index 2, slot 0. The lamp follows at index 3.
The [light and bulb requests](game-122-NetTimedAction.md#drinking-appliances-and-plowing)
in solo extra-actions 44 and 46 independently identify the red lamp.

| Cell | X | Y | Sprite key | RGB |
| --- | ---: | ---: | --- | --- |
| 42_40 | 10771 | 10273 | lighting_indoor_01_40 | 240, 240, 200 |
| 42_40 | 10772 | 10274 | lighting_indoor_01_10 | 181, 45, 70 |
| 44_26 | 11306 | 6668 | lighting_indoor_01_11 | 240, 240, 200 |
| 22_20 | 5738 | 5265 | lighting_indoor_01_12 | 50, 80, 150 |

Ruzoid binds the checked positions to the embedded tile catalog at
startup. These fixtures have no state-changing action or stored overrides.
Their reliable unordered snapshots join the existing paced object queue
on publication, entry into the chunk window or a nearby
[216 request](game-216-ChunkObjectStateRequest.md). This is Ruzoid's
read-only replay policy. A request never sets activation, color, power,
bulb ownership or inventory. Saved panes, locks and door changes remain
independent. Toggle normally uses ID 197. Removing a bulb requires an
item with the source color, which a plain item cannot represent.

## Client report

`CombatManager.shootPlacedItems` clears the bulb of a struck non-room
light for a local shooter and calls `syncCustomizedSettings`. The
reference receiver only considers missing-bulb reports on a non-room
light with an existing bulb, within 1.2 times the relevant chunk range
converted to tiles. It clears that bulb and projects its own settings
to nearby peers. Ruzoid lacks a verified ballistic hit on these lamps,
so no client ID 214 report changes an object or triggers redistribution.

**UNVERIFIED** — an actual bulb-present envelope, client-side receipt of
these initial states, the client report on the wire and dynamic power drain.
Source-derived tests do not count as additional capture coverage.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)

## Indexed dresser lamps

The four original lookup checks above remain regression points in the
expanded index of 4,016 fixtures. The independent `--sites` pass verifies a complete room stack,
a single primary dresser support and a final independent lamp in the
same stock sheet. A floor or wall overlay consuming no index does not
advance the support ordinal. For every address the game object immediately
after the support is the lamp. The embedded catalog must still identify
a standalone table-top movable light with all three color components.
ID 214 carries the indexed floor and lamp ordinal rather than a fixed
ground-floor location. Publication is the same bounded replay as for
the original fixtures. Electrical circuits, removed bulbs, lamps on
other kinds of furniture and live upper-level delivery remain **UNVERIFIED**.
