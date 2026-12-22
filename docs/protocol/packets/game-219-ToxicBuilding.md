# ToxicBuilding

[Packet index](README.md) | Game ID 219 | `86 00 db`

## Build 42.23.0 reference layout

Server to client. Two i32 tile coordinates identify a toxic building. The client resolves the location before applying the alert.

Source: `PacketTypes.PacketType.ToxicBuilding` and `GameClient::receiveToxicBuilding`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
