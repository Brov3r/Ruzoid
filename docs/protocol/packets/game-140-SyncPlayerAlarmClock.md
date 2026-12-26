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

## Carried AlarmClock2

`AlarmClock.syncAlarmClock_Player` sends the long form for a clock whose
direct container belongs to a player. `SyncPlayerAlarmClockPacket`
resolves the instance in that inventory. A full update stops current
ringing, sets enabled, hour and minute, then restores the supplied
suppression value. A stop alone keeps the schedule. The server sends
to relevant connections including the owner. Clients resolve the item,
apply the same fields and call `AlarmClock.update`. Both directions use
Reliable delivery without an ordering channel.

The multiplayer minute is rounded down to a ten-minute bucket. A value
of −1 in `forceDontRing` indicates no suppressed bucket. Stopping sets
the current bucket and clears the ring start time. An enabled clock
clears suppression when the minute bucket changes. The stock client
sender above writes stop=false. The short form is present in the packet
reader and server `syncStopRinging` path. Its use by a real client is
**UNVERIFIED**.

### Persisted item

`Item.InstanceItem`, `InventoryItem.save/load` and `AlarmClock.save/load`
select a dedicated type for `Base.AlarmClock2` (Ruzoid dictionary entry
77, weight 1.0). The accepted version-253 save has the seven-byte
registry/marker/instance identity, ordinary initialized header and zero
wet cooldown, then exactly these 17 bytes.

| Offset in suffix | Value |
| ---: | --- |
| 0 | i32 hour, 0 to 23 |
| 4 | i32 minute, 0 to 50 in steps of ten |
| 8 | bool enabled |
| 9 | f32 world hours when ringing started, −1 for idle |
| 13 | i32 suppressed minute bucket or −1 |

Ruzoid accepts idle records only. Initial loot uses a separate seed
stream for a disabled clock in some newly discovered dresser slots.
This is a Ruzoid distribution choice. It does not change existing slots,
plain-item eligibility or wearable watch support.

The tick accepts only the confirmed primary slot with a matching root
clock and no pending write or timed window operation. A changed schedule
is a cancellable, immutable action. Equal reports do not start a write.
A stop is limited to the enabled clock's current ten-minute interval.
The owner receives the previous full setting on cancellation or known
failure. After the character snapshot commits the owner and nearby
viewers receive the server form with the assigned OnlineID. Nothing
is created by a report. [Floor clocks](game-141-SyncWorldAlarmClock.md)
use a different address.

The Ruzoid subset stores schedules. It does not simulate ongoing ringing,
sleep or sound propagation. Actual stock UI timing, this generated save
and both wire forms remain **UNVERIFIED** on the wire.
