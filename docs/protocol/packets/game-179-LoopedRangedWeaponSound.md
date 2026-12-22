# LoopedRangedWeaponSound

[Packet index](README.md) | Game ID 179 | `86 00 b3`

## Build 42.23.0 reference layout

Both directions. Boolean stop and i16 player ID. On stop, a boolean indicates whether to cancel the previous sound. Otherwise UTF sound name, f32 X and Y, i8 floor and f32 interior and room size values start a firearm loop. The recipient changes the loop belonging to that player.

Source: `PacketTypes.PacketType.LoopedRangedWeaponSound` and `LoopedRangedWeaponSoundPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
