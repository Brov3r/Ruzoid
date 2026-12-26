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

## Loose AlarmClock2

`AlarmClock.syncAlarmClock_World` reports a clock with a world placement.
`SyncWorldAlarmClockPacket` resolves a loose world object by the supplied
square and its item's instance ID. This is neither a square object index
nor a nested container. The receiver applies the same schedule and stop
semantics as [carried clocks](game-140-SyncPlayerAlarmClock.md#carried-alarmclock2).
The server sends to relevant connections, including the sender, and the
client updates the resolved clock. Both directions use Reliable delivery.

Ruzoid requires an introduced, reachable clock in the confirmed sender's
floor window. Active inventory proposals, incomplete floor introductions
and conflicting item or square reservations exclude the operation. Only
an enabled clock in its current ten-minute interval can be stopped. A
changed schedule passes one cancellable policy decision. A cancellation
or known failure returns the previous setting privately.

SQLite compares the entire old placement and updates its record and
[cached insertion](game-129-AddItemToMap.md) in place. The original
object index, offsets, age and identity survive. The tick publishes the
new setting only after the write succeeds and only to known nearby
viewers. New introductions and pickups then use the committed save.
The exact floor UI, the short stop request from a client, timing of
ringing and stock wire compatibility are **UNVERIFIED**.

## Physical access

The tick checks intervening edges before authorizing a change to a floor alarm.
A blocked target cannot be modified. The [access rules](game-134-RequestItemsForContainer.md#physical-access)
use the last approved position. The wire layout is unchanged. Live
client feedback when access is blocked is **UNVERIFIED**.
