# Statistics

[Packet index](README.md#two-player-observations) · Game ID 186 · `86 00 ba` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 3 | 1 | US-0 | 42332 | 42760 |
| N | Server | 4 | 9193 | 1 | RS-0 | 42436 | 42698 |

Reference: `PacketTypes.PacketType.Statistics` and `StatisticsPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Exchange network statistics. The statistics packet delegates to direction-specific statistics serializers. Its length depends on the sample and source.

**UNVERIFIED** — Individual counters, reset intervals and units.

## Build 42.23.0 reference layout

Both directions. The client sends a header-only query. The server serializes three Kahlua tables in network, performance and game statistics order. The client reads these into the remote statistics view. Each table uses a nonnegative i32 pair count and tagged keys and values. The supported tags are 0 UTF, 1 f64, 2 nested table, 3 boolean. Local limits are 4096 pairs per table and eight levels.

Source: `PacketTypes.PacketType.Statistics` and `StatisticsPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
