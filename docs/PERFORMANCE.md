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

## Embedded map cost

Run the [map measurement](../crates/world/tests/geometry_cost.rs) alone in
a fresh process. This measures in-memory initialization directly from the
embedded streams, followed by reads through the normal terrain and
structure APIs. It does not open a disk cache, world, socket or game.

```powershell
cargo test --release -p world --test geometry_cost -- --ignored --nocapture
```

`prepare_us` times `world::storage::prepare`, including the other embedded
storage indexes. It excludes process startup, the SQLite catalog and saved
world restoration. The first pass then warms up the lookup code at each
of 77,937 door records and its west and north neighbors. `median_us` is the
median of eleven further passes over 233,811 positions. Each pass reads
both directories and checks a combined floor and object count. The build
and [map tests](../crates/world/tests/unit/geometry/embedded.rs) separately
compare all 34,741,911 bytes to the scanner outputs.

The two directories occupy 33.13 MiB of heap for the life of the process.
On a cache miss the decoder uses one 8 MiB dictionary at a time.
The old executable mapped the uncompressed directories as file-backed
data, so memory pressure can differ even when the lookup times match.
There is no XZ decoder or map file access in the simulation loop.

### Windows x64 release comparison

The baseline used the original release profile and uncompressed map at
`adccc2c` with the same measurement code. The new build used LZMA2, full
LTO, one code generation unit and optimization level 3. On the machine
described above, six fresh processes per build ran the map measurement
in rotating order. All passes returned the same aggregate of 846,984.

| Median across processes | Original | Packed |
| --- | ---: | ---: |
| Map preparation | 5.41 ms | 958.40 ms |
| Warm pass | 29.91 ms | 30.06 ms |
| Range of warm pass medians | 29.69–31.85 ms | 29.20–30.73 ms |

In a separate pair of map runs, the Windows process peak working set
rose from 26.77 to 69.40 MiB. A private memory sample during the warm
pass rose from 5.75 to 43.09 MiB. These figures include the test harness
and allocator overhead. The benchmark touches only a subset of the
original file-backed map. A running server can have a different working
set as players move around the world.

The dense observer workload ran in rotating order across four profiles,
with 24 fresh processes per profile. The table shows medians of the
per-process percentiles. Neither the baseline nor the selected build
exceeded 50 ms or left queued commands in any of the 28,800 measured
ticks per build.

| Observers | Original p95 | Packed p95 | Original p99 | Packed p99 |
| ---: | ---: | ---: | ---: | ---: |
| 32 | 27 µs | 26.5 µs | 36.5 µs | 35.5 µs |
| 128 | 178.5 µs | 180 µs | 235 µs | 236.5 µs |

Thin LTO with one code generation unit reached 193 µs at p95 with
128 observers. Full LTO kept that figure closer to the original at the
cost of a slower release link. These local measurements do not establish
performance on other machines or during sustained multiplayer sessions.

## Server restarts

The [startup cache](SERVER.md#standalone-startup) adds 11,776 bytes to the
Windows x64 executable and occupies 34,741,911 bytes on disk once created.
The measurements below used full LTO release builds on the same machine
with and without the cache. Each started with an isolated directory and
loopback configuration, with no saved world or catalog. Each first start
was followed by seven restarts of that same world in fresh processes.
Each process exited through Ctrl+C with `saved=true` and zero sessions.

| Time to `UDP server started` | Embedded streams only | With disk cache |
| --- | ---: | ---: |
| First start | 1,494.1 ms | 1,540.2 ms |
| Median restart | 1,148.6 ms | 259.6 ms |
| Restart range | 1,145.7–1,203.0 ms | 253.3–303.9 ms |

Elapsed time runs from process creation through receipt of the console
record after the socket binds. It includes catalog and player storage
startup. The separate `map indexes ready` record times the cache check,
index preparation and any cache installation. It excludes earlier
registry work, which can already initialize the smaller storage arrays.
The first build of `data/map.cache` took 988.5 ms. On seven cache hits,
the median was 27.1 ms (26.8–31.6 ms), including both SHA-256 checks.
The cache modification time stayed unchanged across all seven hits.
OS file caches were left intact. Restarts after an OS reboot, Linux
timings and worlds with active player saves remain **UNVERIFIED**.

To reproduce, copy the release executable into a fresh writable directory
and use a free loopback port. Record `prepare_us` and the elapsed time to
the UDP message on each run. Stop each process cleanly and leave its
directory intact. Only the first run should report `source="rebuilt"`.
For a recovery check on a disposable copy, change one byte in either
directory while stopped. The next start must rebuild the exact scanner
bytes and preserve the world dictionary. The following start must hit
the cache again.
