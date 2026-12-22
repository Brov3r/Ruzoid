# WakeUpPlayer

[Packet index](README.md#game-packets) · Game ID 96 · `86 00 60` · **Both directions**

## Source-derived layout

The client signals waking. The server clears sleep and elapsed sleep time and informs other
clients. The receiving client calls the waking routine.

Fields after the three-byte envelope are big-endian.

i16 actor.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.WakeUpPlayer`, `WakeUpPlayerPacket`,
`ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
