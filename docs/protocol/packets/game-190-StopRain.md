# StopRain

[Packet index](README.md) | Game ID 190 | `86 00 be`

## Build 42.23.0 reference layout

Server to client. The server sends only the envelope. The receiver stops rain without reading any fields.

Source: `PacketTypes.PacketType.StopRain` and `GameClient::receiveStopRain`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
