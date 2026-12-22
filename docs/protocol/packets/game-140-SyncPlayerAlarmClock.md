# SyncPlayerAlarmClock

[Packet index](README.md#game-packets) · Game ID 140 · `86 00 8c` · **Both directions**

## Source-derived layout

The client updates a carried alarm. The server checks relevance, updates the alarm and sends the
change near the actor. Receiving clients update the alarm.

Fields after the three-byte envelope are big-endian.

i16 actor, i32 clock item ID and bool stop ringing. When false, append i32 hour, i32 minute, i32
force-don't-ring value and bool alarm set.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncPlayerAlarmClock`,
`SyncPlayerAlarmClockPacket`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
