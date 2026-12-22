# NACK

[Packet index](README.md) · RakNet framing · `a0` · **Both directions**

Report missing datagram numbers after a gap. Feedback addresses the opposite
direction's [data datagrams](raknet-Data.md). The UDP payload starts with
`a0`, a BE u16 interval count, then one entry per interval. Tag `01`
carries a single LE u24 datagram number. Tag `00` carries the first
and last LE u24 numbers of an inclusive range.

In the loss experiment the peer received 0, 1, 3, 5, 6, 9, 13 and 14.
It reported 2, 4, 7–8 and 10–12 as missing. Ruzoid can retry reliable
records for the latest attempt with a new datagram number. A late
negative report for an older attempt cannot cause another retry.

Ruzoid accepts later gap fills without stopping the receive window.
**UNVERIFIED** — the exact native congestion and retry policy.

[Feedback fixtures](../../../crates/protocol/tests/reliability.rs) · [Capture evidence](README.md#reference-experiments)
