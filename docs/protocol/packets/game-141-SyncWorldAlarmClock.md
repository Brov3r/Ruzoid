# SyncWorldAlarmClock

[Packet index](README.md#game-packets) · Game ID 141 · `86 00 8d` · **Both directions**

## Source-derived layout

The client updates an alarm on a tile. The server updates the alarm and sends the change to
relevant clients, which update their clocks.

Fields after the three-byte envelope are big-endian.

Square coordinates, i32 clock item ID and bool stop ringing. When false, append i32 hour, i32
minute, i32 force-don't-ring value and bool alarm set.

Square coordinates are i32 X, i32 Y and i8 Z in tiles.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncWorldAlarmClock`,
`SyncWorldAlarmClockPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
