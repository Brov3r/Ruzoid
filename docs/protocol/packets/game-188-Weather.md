# Weather

[Packet index](README.md#two-player-observations) · Game ID 188 · `86 00 bc` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 4 | 51 | 1 | R | 448 | 7477 |
| N | Server | 1 | 51 | 1 | R | 4122 | 4122 |

Reference: `PacketTypes.PacketType.Weather` and `WeatherPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Publish weather and visibility. Dawn and dusk bytes, thunder-day flag, moon, ambient minimum and maximum and view-distance minimum and maximum floats precede the weather string and remaining weather data.

The server also sends a separate [climate snapshot](game-191-ClimateManagerPacket.md).

## Build 42.23.0 reference layout

Server to client. Two bytes give dawn and dusk, followed by a thunder boolean, f32 moon, minimum and maximum ambient brightness and minimum and maximum viewing distance. The weather name is UTF. ErosionMain.sendState adds three i32 values (erosion ticks, ticks and epoch), two snow fraction bytes (today and yesterday) and f32 time of day in hours. The receiver updates weather and erosion clocks.

Source: `PacketTypes.PacketType.Weather` and `WeatherPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Entry weather and erosion

`GameServer.receivePlayerConnect` invokes `sendWeather` after chat setup and
before the local player introduction. `WeatherPacket.write` uses the legacy
`GameTime` settings. Ruzoid uses the initial dawn and dusk bytes 12 and 3,
moon 0, no thunder and ambient limits 0.24 and 1. The legacy `IsoWorld`
weather name is `sunny`. The five bytes of this word plus the 46 bytes of
fixed fields match the observed 51-byte envelope size. Viewing bounds in
tiles follow `ClimateManager.updateViewDistance`, using the very same fog
and daylight factors as the entry climate. The client sets the legacy
fields and applies the erosion counters.

With the [advertised tick unit](game-043-RequestData.md) of 288, default
erosion speed 3, zero custom erosion days and no initial elapsed days,
`ErosionMain.mainTimer` advances a tick per ten game minutes. Each 288 ticks
advance the erosion counter. The epoch advances at local midnight.
Ruzoid derives all three from persisted active time, starting at 09:00.
Both snow bytes are zero. `ErosionMain.receiveState` reads but discards the
snow bytes and trailing fractional hour, and can refresh the map on a new
epoch or erosion step. Changes to individual vegetation objects are outside
this projection. Numeric agreement with a stock trace and live rendering
of this new entry sequence remain **UNVERIFIED**.
