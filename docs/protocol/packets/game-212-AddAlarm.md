# AddAlarm

[Packet index](README.md) | Game ID 212 | `86 00 d4`

## Build 42.23.0 reference layout

Server to client. Two i32 tile coordinates locate the alarm. The client triggers the building alarm for that location.

Source: `PacketTypes.PacketType.AddAlarm` and `GameClient::receiveAddAlarm`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
