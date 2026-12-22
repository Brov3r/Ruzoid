# TimeSync

[Packet index](README.md) · Game ID 100 · `86 00 64` · **Both directions**

Estimate the server clock offset from a timed round trip.

The client sends a reliable unordered 19-byte envelope alongside [PlayerConnect](game-006-PlayerConnect.md)
in A689/B580. It contains two i64 values, the client's monotonic time in
nanoseconds and a zero placeholder for the server reading.

`TimeSyncPacket` writes the client and server readings in that order.
The responses A693 and B582 carry the same `0064` ordinal, record
flag `40` and 19-byte envelope. In each pair the first eight time
bytes are an exact echo. The second word holds the server's own
monotonic nanosecond reading. These clocks may have different origins.

The first sample uses a zero server word. The client can immediately
resample when its estimated clock shift changes by more than 10 ms.
`PacketsCache.getPacket` supplies the same object to the receive and send
paths. `TimeSyncPacket.setData` refreshes only the client's own reading
on send, retaining the server's last reply in the second word.
Ruzoid bounds this untrusted value by the current monotonic server time
and always supplies its own new reading. Neither word sets the game clock.

On 2026-12-22 a stock 42.23.0 client on loopback sent a second 19-byte
request with a fresh client sample and a server word equal to a preceding
Ruzoid reply. Rejecting that word had ended the connection shortly after
`PlayerConnect`. The sanitized `connect-time-resample.bin` fixture retains
this relationship to `connect-time-reply.bin`. The two official joins
only show the initial exchange.

On receipt, `TimeSyncPacket.processClient` passes the echoed send time,
server reading and local arrival time to `GameTime.syncServerTime`.
**UNVERIFIED** — initial requests with a nonzero second word.

[Fixture tests](../../../crates/protocol/tests/connect.rs) · [Reference joins](README.md#evidence-and-units)
