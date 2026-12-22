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

**UNVERIFIED** — Weather evolution, remaining values and interactions with the climate packet.

## Build 42.23.0 reference layout

Server to client. Two bytes give dawn and dusk, followed by a thunder boolean, f32 moon, minimum and maximum ambient brightness and minimum and maximum viewing distance. The weather name is UTF. ErosionMain.sendState adds three i32 values (erosion ticks, ticks and epoch), two snow fraction bytes (today and yesterday) and f32 time of day in hours. The receiver updates weather and erosion clocks.

Source: `PacketTypes.PacketType.Weather` and `WeatherPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
