# SyncCustomLightSettings

[Packet index](README.md#two-player-observations) · Game ID 214 · `86 00 d6` · **Server → client**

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

**UNVERIFIED** — bulb-present updates, object-specific defaults and power drain.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)
