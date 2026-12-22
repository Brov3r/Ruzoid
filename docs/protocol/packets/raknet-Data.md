# Data datagram

[Packet index](README.md) · RakNet framing · `84` or `8c` · **Both directions**

Carry one or more records after offline negotiation. The receiver tracks
the datagram number for [ACK](raknet-ACK.md) and [NACK](raknet-NACK.md),
then processes each record by delivery mode. It reassembles split bodies
before dispatching inner control IDs or game envelopes.

## Connected framing across both files

The following parsing checks consume each captured payload exactly. They
describe only the combinations seen here. See [analysis method](README.md#reproduction).

| Observation | A | B |
| --- | ---: | ---: |
| Offline packets including any ping/pong | 4 | 6 |
| `84` / `8c` data datagrams | 746 / 434 | 411 / 280 |
| `c0` ACK datagrams | 494 | 233 |
| Client / server data sequence numbers | 0–220 / 0–958 | 0–105 / 0–584 |
| Data datagrams containing multiple records | 277 | 97 |
| Encapsulated records including fragments | 2,114 | 909 |
| Fragments / complete groups | 109 / 31 | 83 / 16 |
| Complete `86` messages after reassembly | 1,926 | 792 |
| Distinct game IDs | 68 | 60 |

- In `84` and `8c`, bytes 1–3 are a 24-bit LE datagram number. Each direction
  starts at zero and advances by one without gaps. Records start at offset 4.
  **UNVERIFIED** — the operational significance of the differing flag bit.

- Each record starts with one flag byte and a BE 16-bit body length in bits.
  In these two joins all bit lengths are multiples of eight. After the fields below,
  advance by precisely this many body bytes to locate the next record.

| Flags | A / B count | Fields between bit length and body |
| --- | ---: | --- |
| `00` | 111 / 57 | None |
| `40` | 1,008 / 586 | LE 24-bit reliable index |
| `60` | 886 / 183 | Reliable index, LE 24-bit ordering index, one channel byte |
| `50` | 67 / 63 | Same as `40` plus fragment metadata |
| `70` | 42 / 20 | Same as `60` plus fragment metadata |

Reliable indices advance separately from datagram numbers, without gaps in each
direction. Fragment metadata fits BE 32-bit count, BE 16-bit group and BE 32-bit
index. Grouping by direction and group within each trace yields every index from
zero to count minus one exactly once. Each reconstructed body begins with `86`.
This is an offline consistency check. **UNVERIFIED** — group reuse, bounds,
expiry and delivery behavior under reordering. Never allocate from an unchecked count.

### Delivery observations

A792 contains four ordered records. The first three have channel zero and
indices 54, 53, 52, following index 51 in A791. The fourth uses a different
channel. B639 likewise has channel-zero indices 11, 10, 9. On both runs,
grouping complete bodies by direction and channel produces a gap-free set
of ordering indices starting at zero. Ordering and reliable indices are
independent. The largest observed lead over the next expected ordering
index is 10 in A and 2 in B.

The largest observed fragment group has 12 parts and 16,778 body bytes.
All fragments of a given group share the same record flags and, where
present, ordering index and channel. Each has a separate reliable index.
The first fragment of A707 and the first record of A708 form an ordered
group. Four unrelated ordered records follow the final fragment in A708.
The largest observed ACK interval covers 82 datagrams. These are sample
maxima, not protocol limits.

## Reference experiments

On IPv4 loopback the installed no-Steam Java binding drove the native library
as client and server. A local UDP peer varied delivery, capacity, MTU and
test-only credentials. No game login was involved. Numbers below are hex
for bytes and decimal for counters. See also [the two joins](README.md).
The fixtures in `crates/protocol/tests/fixtures` replace GUIDs, endpoints,
clock values and secrets. Synthetic message bodies use `86 00 2a` and a
position byte. That prefix implies no game semantics.

Native sends on channel 2 with modes 0 through 4 gave `00`, `20`, `40`,
`60` and `80`. After the BE16 bit count come the reliable LE24 (modes
2–4), sequencing LE24 (1 and 4), then ordering LE24 and channel (1, 3,
4). Two mode 1 sends used sequence 0 then 1 at order 0. Mode 3 consumed
order 0. Two mode 4 sends then used sequence 0 and 1 at order 1.
Modes 5, 6 and 7 used the headers of 0, 2 and 3. Receipts are local.
With 1,904-byte bodies modes 0–4 produced split flags `50 90 50 70 90`.
Parts use up to MTU minus 60 bytes. The extra sequencing field produces
a 1,459-byte datagram at MTU 1,492.

The [invalid password](raknet-18-InvalidPassword.md) experiment also produced a non-byte-aligned record.

## Ruzoid transport policy

The following are local limits and behavior choices. They are not claims about
the official server's defaults or undocumented behavior.

- Limit data payloads to 1,459 bytes at the largest MTU and a split message to 64 parts of at
  most 1,432 bytes each. Do not allocate a buffer based on the advertised
  count. Bound active groups and buffered ordered bodies separately. Delivery
  indices start at zero per channel. Finish reassembly before ordering.
- Keep one in-memory session per endpoint pair. Match the client GUID across
  `07` and `09`, and match the echoed token in `13` to the one sent in `10`.
  Supply the server GUID, local address slots and time bytes from the caller.
  An endpoint mismatch is unsupported in this direct IPv4 profile.
- A completed transport permits delivery of opaque `86` bodies to the caller.
  It does not authenticate a game account. The transport codec preserves
  the voice request and response fields without interpreting audio.
  Do not log bodies, addresses, tokens or GUIDs.
- Treat malformed input, unsupported transitions and exhausted receive budgets
  as session errors. The caller owns session lifetime and must release stale
  sessions. The `net` crate opens no sockets and starts no timers.
- The receive windows allow offsets 0–2,047 from the next new datagram
  and first missing reliable record. At most 16 groups and 32 complete waiting messages
  may coexist per peer. A channel lead of 2,048 or greater is rejected.
  The sender uses `84`, one record per datagram, zero-based indices, and at
  most 1,024 unacknowledged reliable datagrams. Retries retain bounded copies and use fresh datagram numbers.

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

## Runtime checks and local budgets

An earlier Rust listener on loopback accepted the native Build 42.23.0
peer and a second synthetic endpoint concurrently. A third endpoint received
`14` at the configured two-slot limit. Withholding the acceptance ACK produced
a new datagram carrying the same acceptance. Sending datagram 3 after 1
triggered a NACK for 2. A synthetic game envelope led to native event 21.
For a protected listener the native peer reported event 24 with a wrong
credential, then event 16 on an immediate fresh attempt with the matching
synthetic PZcrypt value. These tests used the installed transport library
without launching the game's graphical client. The current listener
uses separate [transport and game capacity limits](../../SERVER.md#transport-and-player-capacity).
See the [multi-peer checks](README.md#multi-peer-transport-and-voice)
for concurrent transport indices and voice channel closure.

The outbound window starts at 256 reliable records, halves on loss at most
once per base timeout down to 64 and grows by one per window of positive
feedback up to 1,024. Full windows return a local error without consuming
indices. Each record allows eight retries. A pass returns at most 32 retries.
The base timeout starts at one second, then uses smoothed RTT plus four
deviations clamped to 100 ms through four seconds. Per-record delay backs
off exponentially to four seconds. Feedback contains up to 64 ranges.
