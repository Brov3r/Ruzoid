# ACK

[Packet index](README.md) · RakNet framing · `c0` · **Both directions**

Confirm receipt of data datagrams. Feedback addresses the opposite
direction's [data datagrams](raknet-Data.md). The UDP payload starts with
`c0`, a BE u16 interval count, then one entry per interval. Tag `01`
carries a single LE u24 datagram number. Tag `00` carries the first
and last LE u24 numbers of an inclusive range.

In joins A and B all `c0` payloads start with `c0 00 01`. A single number follows `01` as
a 24-bit LE value (368 in A, 141 in B). A range follows `00` as two
inclusive LE 24-bit endpoints (126 in A, 92 in B). Every acknowledged number
refers to an earlier data datagram in the opposite direction. Each data
number is covered exactly once. A6/B8 are `c0 00 01 01 00 00 00`.

The [loss experiment](raknet-Data.md#reference-experiments) also produced
one ACK with four received intervals. Withheld ACKs led to fresh datagram
numbers with unchanged reliable indices, sometimes in new batches.
In Ruzoid an ACK of any attempt retires the corresponding reliable record.
An ACK alone establishes no game-level result.

[Feedback fixtures](../../../crates/protocol/tests/reliability.rs) · [Capture evidence](README.md#reference-experiments)
