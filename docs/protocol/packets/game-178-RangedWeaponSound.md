# RangedWeaponSound

[Packet index](README.md) | Game ID 178 | `86 00 b2`

## Build 42.23.0 reference layout

Both directions. UTF sound name, f32 X and Y in tiles, i8 floor, i16 player ID, two f32 acoustic values for the interior and room size. The recipient plays the positional firearm cue.

Source: `PacketTypes.PacketType.RangedWeaponSound` and `RangedWeaponSoundPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
