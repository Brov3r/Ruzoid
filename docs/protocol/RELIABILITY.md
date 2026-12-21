# Build 42.23.0 transport under loss

## Reference experiments

On IPv4 loopback the installed no-Steam Java binding drove the native library
as client and server. A local UDP peer varied delivery, capacity, MTU and
test-only credentials. No game login was involved. Numbers below are hex
for bytes and decimal for counters. See also [the two joins](RAKNET.md).
The fixtures in `crates/protocol/tests/fixtures` replace GUIDs, endpoints,
clock values and secrets. Synthetic message bodies use `86 00 2a` and a
position byte. That prefix implies no game semantics.

* After 0 and 1 we sent 3, 5, 6, 9, 13 and 14. The peer sent `a0` for
  missing 2, 4, 7–8 and 10–12 and `c0` for four received intervals.
  Both headers precede a BE16 count. Tag `01` carries one LE24, `00` two
  LE24 inclusive endpoints. Withheld ACKs produced new datagram numbers
  carrying the original reliable indices, sometimes in new batches.
* Native sends on channel 2 with modes 0 through 4 gave `00`, `20`, `40`,
  `60` and `80`. After the BE16 bit count come the reliable LE24 (modes
  2–4), sequencing LE24 (1 and 4), then ordering LE24 and channel (1, 3,
  4). Two mode 1 sends used sequence 0 then 1 at order 0. Mode 3 consumed
  order 0. Two mode 4 sends then used sequence 0 and 1 at order 1.
  Modes 5, 6 and 7 used the headers of 0, 2 and 3. Receipts are local.
  With 1,904-byte bodies modes 0–4 produced split flags `50 90 50 70 90`.
  Parts use up to MTU minus 60 bytes. The extra sequencing field produces
  a 1,459-byte datagram at MTU 1,492.
* Without replies the client tried MTUs 1,492, 1,200 and 576 in that order
  (Request 1 length MTU minus 28). Both replies and Request 2 carry the
  same negotiated BE16. Repeating Request 1 yielded Reply 1. Repeating
  Request 2 for the same pending peer yielded Reply 2.
* The native server returned `19 06`, offline marker and server GUID for
  an incompatible probe. Reusing the connected GUID or exceeding capacity
  gave `12` or `14`, marker and server GUID. The native client also accepted
  `11` (failed) and `17` (banned) in the latter layout. These two fixtures
  are client-tested inputs based on [RakPeer](https://github.com/facebookarchive/RakNet/blob/master/Source/RakPeer.cpp).
  Their emission by this server build is **UNVERIFIED**. The client also
  reported failure locally after exhausting its probes. Connection lost
  (`16` in the Java binding) is a local event here.
* A nonempty transport password followed the `09` GUID, time and zero
  security byte with no length prefix. A mismatch produced a reliable
  record with **nine bits** and storage bytes `18 08`. The client reported
  invalid password. The unused padding bits are **UNVERIFIED**.
  Native kick sent reliable ordered `15` on channel zero and retried it.
  No text reason was observed.

## Ruzoid policy

Use independent modulo-2²⁴ counters. A new datagram gap triggers a NACK.
Old datagrams can fill holes without stalling the window. Suppress duplicate
reliable records across retries. Release the latest sequenced update for
the current ordering position before advancing through ordered messages.
Bound feedback and pending data without expanding remote intervals.
A receipt covers every fragment and ends on ACK or loss. ACK of any attempt
retires the record. Only the newest attempt can trigger a negative retry.

A monotonic caller clock drives keepalive, retransmission and expiry.
Estimate smoothed RTT and mean deviation with the weights and ambiguity
rule from [RFC 6298](https://www.rfc-editor.org/rfc/rfc6298.html), using
local bounds for the retransmission interval. The limits, retry policy,
window sizes, ASCII password restriction and timeout values are local
choices. Exact native congestion control, counter rollover under live
load and other MTU profiles remain **UNVERIFIED**.

## Password boundary

The read-only `UdpEngine` delegates the transport password to `PZcrypt`.
An empty string stays empty. For a nonempty string both endpoints use
bcrypt version 2a, cost 12 and the same fixed protocol salt. An isolated
call to the installed `PZcrypt.hash` with synthetic input `ruzoid-test`
provided the comparison vector in the server settings tests. The resulting
60 ASCII bytes act as a reusable secret on this unencrypted transport.
Never log or store them as an account password. End-to-end entry through
the stock password UI remains **UNVERIFIED**.

## Runtime checks and local budgets

The persistent Rust listener on loopback accepted the native Build 42.23.0
peer and a second synthetic endpoint concurrently. A third endpoint received
`14` at the configured two-slot limit. Withholding the acceptance ACK produced
a new datagram carrying the same acceptance. Sending datagram 3 after 1
triggered a NACK for 2. A synthetic game envelope led to native event 21.
For a protected listener the native peer reported event 24 with a wrong
credential, then event 16 on an immediate fresh attempt with the matching
synthetic PZcrypt value. These tests used the installed transport library
without launching the game's graphical client.

The outbound window starts at 256 reliable records, halves on loss at most
once per base timeout down to 64 and grows by one per window of positive
feedback up to 1,024. Full windows return a local error without consuming
indices. Each record allows eight retries. A pass returns at most 32 retries.
The base timeout starts at one second, then uses smoothed RTT plus four
deviations clamped to 100 ms through four seconds. Per-record delay backs
off exponentially to four seconds. Feedback contains up to 64 ranges.
