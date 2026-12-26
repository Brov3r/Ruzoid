# ClimateManagerPacket

[Packet index](README.md) · Game ID 191 · `86 00 bf` · **Server → client**

Send the current climate, including the light levels the client uses to render the world.

## Evidence

The official server sent a subtype 0 snapshot in A698 and B588, after the
local [ConnectedPlayer](game-007-ConnectedPlayer.md) reply and before
SyncPuddles in the same datagram as the snapshot. A1277 and B784 carry
later snapshots. All four records use reliable, unordered delivery
(`40` hex) and have 152 bytes including the game envelope.

Both joins start at 09:00. A698 has no fog and B588 has dense fog.
Their ambient levels are about 0.846 and 0.854, their night strengths
are zero and their view distances are about 82.17 and 45.12 respectively.
The separate Weather message in A696 and B586 supplies clock and
visibility parameters and erosion state.

`GameServer.sendInitialWorldState` invokes `ClimateManager.sendInitialState`.
The client uses network values for climate instead of deriving them from
the clock. `RenderSettings` reads light color, intensity, ambient light,
daylight, night strength, desaturation, visibility and fog. Allow about
five seconds for initial interpolation. The server also schedules updates
on changes of ten-minute game time intervals. The captures show an early
refresh in each join, too short to establish a periodic cadence by itself.

The longer [two-player recordings](README.md#two-player-observations)
contain 22 snapshots in M and 38 in N. All are 152-byte dry subtype 0
messages. The median time between transmissions was 37.498 s in M and
37.504 s in N, grouping copies sent within 200 ms of each batch's first
message. Ten game minutes take 37.5 real seconds at the configured 16×
time scale. [SyncPuddles](game-192-SyncPuddles.md) has its own timer.

## Ruzoid entry check

On 2026-12-22 two local entries with the unmodified 42.23.0 client
received an initial snapshot with ambient light 0.869, daylight 0.851
and night strength zero at 09:00. The street, pavement and neighboring
buildings were visible. Indoor areas remained dim. The dry snapshot is
generated from the admission hour. Periodic weather changes and the
state of individual indoor light switches remain **UNVERIFIED**.

The later Ruzoid services recording contained 44 dry snapshots at a
median interval of 9.998 s. That run sent climate alongside the periodic
clock. Ruzoid now refreshes climate on a separate ten-game-minute
boundary. Tick tests cover the transition at 37.5 active seconds.

## Subtype 0 without an active weather period

Offsets start at the first byte of the game envelope. Every scalar marked
`f32` is big-endian. Each flag occupies one byte. Field names and order
follow the observations and the client readers in `ClimateManager`,
`ClimateColorInfo` and `WeatherPeriod`.

| Offset | Type | Meaning in wire order |
| ---: | --- | --- |
| 0 | 4 bytes | `86 00 bf 00` including subtype |
| 4 | 4 × f32 | Desaturation, global light intensity, night strength, precipitation intensity |
| 20 | 4 × f32 | Temperature, fog intensity, wind intensity, signed wind angle intensity |
| 36 | 5 × f32 | Cloud intensity, ambient light, view distance, daylight strength, humidity |
| 56 | 8 × f32 | Global light, interior RGBA then exterior RGBA |
| 88 | 8 × f32 | Fog color, interior RGBA then exterior RGBA |
| 120 | flag | Precipitation is snow, false |
| 121 | 3 × f32 | Air mass, daily air mass, air mass temperature |
| 133 | 3 × f32 | Current snow fraction and snow strength, both zero, then wind power |
| 145 | flag | Fog enabled for the day |
| 146 | f32 | Daily fog strength, present even when the flag is false |
| 150 | flag | Winter sprites enabled, false |
| 151 | flag | Weather period running, false |

The reader consumes all these fields. A light-only prefix would truncate
the message. The encoder supports the dry branch seen in both joins,
including fog. Precipitation, snow, active weather periods with additional
fields and other subtypes remain **UNVERIFIED** on the wire. The server
chooses its own climate values independently of the capture fixtures.

The Ruzoid dry cycle derives wind, cloud cover, temperature and occasional
morning fog from the reset ID and active calendar. The local player and
periodic recipients get the same sky for the same instant, including after
a checkpoint. A viewer interpolates the snapshot without a reply.
The cycle is an independent simulation policy. Wind and fog evolution
in a running client are **UNVERIFIED**.
