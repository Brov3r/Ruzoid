# HitStatistic

[Packet index](README.md) | Game ID 176 | `86 00 b0`

## Build 42.23.0 reference layout

Server to client. Three f32 values describe bullet hit chance, miss chance and ignored damage. The client consumes hit statistics, without awarding damage.

Source: `PacketTypes.PacketType.HitStatistic` and `HitStatisticPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Ranged counters

`PlayerHitPacket.processServer` clears the per-attack counters and
sends this reliable reply only when the processed attack produced
statistics. `CombatManager.incrementStatistic` requires a ranged
weapon and a server-resolved hit roll. The three f32 values are
increments to the bullets-chance-hit, bullets-chance-missed and
bullets-damage-ignored counters. `HitStatisticPacket.processClient`
adds positive values only. A bare-hand shove supplies no such counters.
No all-zero reply is sent for a miss or an injury from glass.
