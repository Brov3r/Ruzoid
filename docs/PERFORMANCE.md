# Simulation tick measurements

## Live server

Set either [log destination](SERVER.md) to `debug` and look for the
`simulation tick window` record. The simulation owner emits one record
per 600 completed ticks, nominally every 30 seconds. A shutdown drain
does not count as a tick. The default `info` level suppresses these records.

The [collector](../crates/server/src/udp/game/ticks.rs) keeps 600 unsigned
64-bit samples, or 4,800 bytes, plus counters. It makes no per-tick heap
allocation. At a window boundary it sorts the samples in place, reports
the nearest ranks and reuses the buffer. No observer identity or packet
data enters the record. Measurements do not change simulation decisions
or the timer's existing missed-tick policy.

| Field | Meaning |
| --- | --- |
| `p95_us`, `p99_us`, `peak_us` | Work duration at ranks 570, 594 and 600, in whole microseconds |
| `wake_lag_us` | Largest delay from a scheduled timer wake to actual execution |
| `over_budget_ticks` | Steps whose own execution exceeded 50 ms |
| `late_ticks` | Steps where wake delay plus execution exceeded 50 ms |
| `commands_peak`, `actions_peak` | Maximum queued inputs before or after a step, excluding permit reservations |
| `worker_peak` | Maximum occupied database worker slots, including producer reservations |
| `commands_full_ticks`, `actions_full_ticks`, `worker_full_ticks` | Steps with zero available permits at either observation |
| `commands_pending_ticks`, `actions_pending_ticks` | Steps with inputs still queued after settlement |

The work interval includes queue sampling, input validation, simulation,
replication scheduling, settlement and the nonblocking checkpoint handoff.
Timer waits, window sorting, log formatting, the UDP owner and the database
worker are outside it. Deadline comparisons use full duration precision.
Queue readings are snapshots. A reserved departure permit reduces
available capacity without adding a queued command. A full input queue
that drains every tick is different from sustained pending work.

## Reproduce the dense observer measurement

Run the opt-in [test](../crates/server/tests/unit/udp/game/ticks.rs)
from the repository root with no game installation or listening socket.

```powershell
cargo test --release -p server --bin Ruzoid udp::game::ticks::tests:: -- --include-ignored --test-threads=1 --nocapture
```

The workload admits and publishes 32 or 128 synthetic characters in a
dense grid with a 13-chunk view. Everyone remains within everyone else's
range. Each character submits one decoded movement observation per
step, alternating between two positions one eighth of a tile apart.
The benchmark runs the production tick body with a simulated 50 ms
delta. It warms up for 100 ticks, then measures 600. It checks every
command batch and all seven coalesced position checkpoints across both
periods. Input preparation and draining worker messages happen outside
the measured interval. The test asserts correctness independently of speed.

### Local run on 2026-12-26

Release profile on Windows x86-64 MSVC, Rust 1.100.1, AMD64 family 25
model 80, 12 logical processors. These are elapsed wall times from one
run on the development machine.

| Observers | Samples | p95 | p99 | Peak | Over 50 ms | Ticks ending with queued commands |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 600 | 35 µs | 40 µs | 130 µs | 0 | 0 |
| 128 | 600 | 246 µs | 262 µs | 415 µs | 0 | 0 |

After connecting the [additional packet handlers](protocol/REGISTRY.md#runtime-routing)
and private status timers, a second release run measured the same
movement workload. The synthetic observers do not perform inventory
operations or exercise every new handler.

| Observers | Samples | p95 | p99 | Peak | Over 50 ms | Ticks ending with queued commands |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 600 | 22 µs | 28 µs | 54 µs | 0 | 0 |
| 128 | 600 | 151 µs | 172 µs | 200 µs | 0 | 0 |

This isolates simulation work. The observer endpoints retain their
subscriptions without consuming UDP output. No SQLite writes, network
delivery, packet loss, repeated visibility transitions, wall-clock
scheduler delays or real game clients are measured. Production player
capacity and real-client latency remain **UNVERIFIED**.
