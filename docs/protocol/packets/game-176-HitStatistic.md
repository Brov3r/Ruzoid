# HitStatistic

[Packet index](README.md) | Game ID 176 | `86 00 b0`

## Build 42.23.0 reference layout

Server to client. Three f32 values describe bullet hit chance, miss chance and ignored damage. The client consumes hit statistics, without awarding damage.

Source: `PacketTypes.PacketType.HitStatistic` and `HitStatisticPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
