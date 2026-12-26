# WaveSignal

[Packet index](README.md#two-player-observations) · Game ID 292 · `86 01 24` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 535 | 40–258 | 117 | R | 484 | 13044 |
| N | Server | 522 | 40–237 | 102 | R | 4293 | 40287 |

Reference: `PacketTypes.PacketType.WaveSignal` and `WaveSignalPacket`. Observed sizes are samples, not protocol limits.

## Broadcast received by the client

`WaveSignalPacket` carries three i32 fields for source X, source Y and
channel. Each of text, GUID and codes has its own one-byte presence flag,
followed when present by an i16 byte length and UTF-8 content. Both runs
carry text and codes without a GUID. Three f32 color components, i32
signal strength and a TV boolean finish the message.

N contains 264 radio and 258 TV envelopes starting at N4293 and N21638.
M contains 240 radio and 295 TV envelopes. Only the server direction is
covered. Test text and codes are replacements, with no broadcast content.

**UNVERIFIED** — other combinations of optional fields and client transmission.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)

## Hourly weather

The dynamic weather station installs a broadcast every game hour
(`WeatherChannel.OnEveryHour`). `RadioChannel.update` uses a zero source,
strength −1, no GUID, a line color and an effects string. `RadioLine` defaults
that string to empty. `ZomboidRadio.SendTransmission` and
`GameServer.sendIsoWaveSignal` distribute a station broadcast to all connections.
Client receivers decide whether it is audible. A [listening report](game-293-PlayerListensChannel.md)
is independent of the schedule.

Ruzoid sends one original, white, plain-text weather report at each new
game hour. Its temperature and humidity come from the same world snapshot
as the lighting update. The station uses the active world's advertised
frequency. Missed intervals coalesce to the latest report. No story text,
scripts, audio or effects are distributed. Reception on a live radio is
**UNVERIFIED**. This path does not implement other stations or weather interference.
