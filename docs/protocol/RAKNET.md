# RakNet connection on Build 42.23.0

The official client and server completed two IPv4 loopback joins in
`-nosteam` mode on 2026-12-21. The codec and the in-memory server session
cover the observed transport subset. No Ruzoid server participated in these runs.

## Evidence and units

| Label | Private run under `captures/nosteam/runs/` | Profile | UDP frames | C → S | S → C | UDP payload bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| A | `20261221-220959-363-join` | New character | 1,678 | 518 | 1,160 | 824,635 |
| B | `20261221-221633-566-join` | Same character after restart | 930 | 257 | 673 | 533,153 |

Both `dumpcap.log` files report zero capture drops. All captured lengths equal
their original frame lengths. This does not measure packet loss on other networks.
Each run has `traffic.pcapng`, `client/` and `server/` logs. The corresponding
`*_connections.txt` logs give the event times below. See [version evidence](VERSION.md).

Frame numbers start at one in each PCAPNG. Offsets start at zero in the UDP
payload. Ranges include both ends. IDs and byte sequences are hexadecimal.
Sizes, counts and offsets are decimal. The `udp.length` field in `timing.tsv`
includes the eight-byte UDP header. All payload lengths here exclude it.
Times in the next table are milliseconds since each run's `05` datagram.
BE and LE mean big-endian and little-endian.

## Message coverage

The README counts distinct offline and connected message IDs in hex.
The [two joins](#connection-timeline) account for `00 01 03 05 06 07 08 09 10 13 15 1c 2c 2d`.
The [transport experiments](RELIABILITY.md#reference-experiments) add
`12 14 18 19` and client-tested refusals `11 17`. All 20 have codecs.
Data, ACK and NACK headers describe datagram framing and are counted
outside this set. The game envelope `86` has its own packet chart.

**UNVERIFIED** — The Build 42.23.0 Java binding in `RakNetPeerInterface`
also names `1f 20 21 2e`. No wire layout for those four is established
by these runs. The chart marks them in amber and excludes the observed
local event `16`. The binding does not enumerate every native message,
so the total number of RakNet packet types remains unknown.

## Connection timeline

| Direction | Payload bytes | Observed event | A frame | A ms | B frame | B ms |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| C → S | 1,464 | `05` Open Connection Request 1 | 1 | 0 | 3 | 0 |
| S → C | 28 | `06` Open Connection Reply 1 | 2 | 0.581 | 4 | 0.152 |
| C → S | 34 | `07` Open Connection Request 2 | 3 | 0.661 | 5 | 0.193 |
| S → C | 35 | `08` Open Connection Reply 2 | 4 | 0.743 | 6 | 0.252 |
| C → S | 28 | Data 0 carries `09` Connection Request | 5 | 1.125 | 7 | 0.329 |
| S → C | 7 | `c0` acknowledges client data 0 | 6 | 1.175 | 8 | 0.385 |
| S → C | 110 | Data 0 carries `10` Connection Request Accepted | 7 | 19.413 | 9 | 23.635 |
| C → S | 219 | Data 1 carries `13`, `2c` and game Login | 8 | 29.465 | 11 | 34.286 |
| C → S | 7 | `c0` acknowledges server data 0 | 10 | 29.537 | 10 | 34.193 |

The last two rows swap order. A also sends data 2 before acknowledging
server data 0. Do not prescribe a single interleaving from these traces.
The first four IDs are at the UDP boundary. From data 0 onward the transport
envelope precedes the inner ID. Looking for a top-level `10` would miss acceptance.

### A separate exchange in B

B1 and B2 are 33-byte payloads on a different client UDP port from B3 onward.
They match the unconnected ping/pong pattern. B1 begins with `01`, eight bytes,
the 16-byte offline marker and eight more bytes. B2 starts with `1c`, echoes
B1 bytes 1–8, contains the same eight server bytes as B4 and ends in the marker.
The last eight bytes of B1 differ from the client identifier in B5.
The reply arrives 0.246 ms after B1. B3 follows about 450 ms after B1.
A has no such pair. **UNVERIFIED** — the triggering UI action, the meaning
of B1's final bytes and whether a standalone status query always behaves this way.
The codec does not require this exchange.

## First exchange and codec contract

The offline marker `M` is exactly `00 ff ff 00 fe fe fe fe fd fd fd fd 12 34 56 78`.
It occurs at offset 1 in A1–A4 and B3–B6. Both request payloads are identical.
The replies differ only within the server identifier. The marker also occurs
at offsets 9 and 17 in B1 and B2 respectively.

| Message | Offset | Bytes | Observed contents |
| --- | --- | ---: | --- |
| Request 1 | 0 | 1 | `05` |
| | 1–16 | 16 | `M` |
| | 17 | 1 | `06`, RakNet protocol byte, distinct from the game build |
| | 18–1463 | 1,446 | All zero padding |
| Reply 1 | 0 | 1 | `06` |
| | 1–16 | 16 | `M` |
| | 17–24 | 8 | Opaque server GUID bytes, reused in Reply 2 |
| | 25 | 1 | `00` in the observed no-security layout |
| | 26–27 | 2 | `05 d4`, BE 1,492, repeated in Request 2 and Reply 2 |

For these IPv4 probes, 1,464 payload bytes + 8 UDP bytes + 20 IPv4 bytes
equals the observed 1,492 MTU value. This does not establish a general MTU
negotiation algorithm. No numeric byte order is assumed for GUIDs.

**Ruzoid policy.** Accept exactly one complete payload of the matching size
and layout. Reject unsupported IDs, markers, protocol bytes, padding, security
flags and MTU values. Always check the size first. Preserve all eight caller-supplied
GUID bytes. No socket I/O, allocation, session creation, GUID generation or automatic
response happens in this codec. See [fixture provenance](../../crates/protocol/tests/fixtures/README.md).

**UNVERIFIED** — nonzero padding, other security modes, IPv6 and Steam transport.
See [reliability experiments](RELIABILITY.md) for the other MTUs and failure responses. A
decoder rejection describes our supported subset, not an observed server rejection.

## Second exchange

| Frame pair | Offsets and observations |
| --- | --- |
| A3 / B5 | `07` at 0, `M` at 1–16, server address at 17–23, `05 d4` at 24–25, client GUID at 26–33 |
| A4 / B6 | `08` at 0, `M` at 1–16, same server GUID as Reply 1 at 17–24, client address at 25–31, `05 d4` at 32–33, `00` at 34 |

For both observed endpoints the seven bytes match `04`, four bitwise-complemented
IPv4 octets and the corresponding UDP port in BE order. The client port changes
between runs. The client GUID recurs in `09`. The client address recurs in
`10` and the server address recurs in `13`. **UNVERIFIED** — address handling
outside loopback and the behavior of a nonzero final flag in Reply 2.

## Connected framing across both files

The following parsing checks consume each captured payload exactly. They
describe only the combinations seen here. See [analysis method](#reproduction).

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
- All `c0` payloads start with `c0 00 01`. A single number follows `01` as
  a 24-bit LE value (368 in A, 141 in B). A range follows `00` as two
  inclusive LE 24-bit endpoints (126 in A, 92 in B). Every acknowledged number
  refers to an earlier data datagram in the opposite direction. Each data
  number is covered exactly once. A6/B8 are `c0 00 01 01 00 00 00`.
  See [controlled loss experiments](RELIABILITY.md) for additional feedback forms.
- Each record starts with one flag byte and a BE 16-bit body length in bits.
  All observed bit lengths are multiples of eight. After the fields below,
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

## Connection messages and login boundary

All offsets here remain relative to the complete UDP payload.

- A5/B7 contain one `40` record with 144 body bits. At 10 is `09`, followed
  by the same client GUID as Request 2 at 11–18, eight bytes at 19–26 that
  recur in the server response, and `00` at 27.
- A7/B9 contain one `60` record with 768 body bits. At 14 is `10`, followed
  by the client address at 15–21, two zero bytes at 22–23, ten seven-byte
  address-shaped slots at 24–93, the echoed bytes at 94–101 and a new
  eight-byte value at 102–109. **UNVERIFIED** — semantics of the zero pair,
  addresses outside loopback, clock units and epoch.
- A8/B11 contain **three** `60` records on channel zero. The first echoes
  bytes 102–109 of A7/B9 at 92–99, following the server address at 15–21
  and ten seven-byte slots at 22–91. Its last eight bytes are at 100–107.

| Record start | Body start | Body bytes | Observed inner message |
| ---: | ---: | ---: | --- |
| 4 | 14 | 94 | `13` New Incoming Connection |
| 108 | 118 | 5 | `2c` voice connection control |
| 123 | 133 | 86 | `86 00 01` game Login, includes the target build string |

The first server `2d` voice reply is in A19/B21. The Login body contains
private fields. Never include these datagrams in fixtures. A symbolic name
does not identify the entire outer datagram.

### Connected control bodies

The offsets below start at the inner ID, after the record header. The
eight-byte time values are opaque. An equality check does not establish
their epoch, units or numeric byte order.

| ID | Body bytes | Observed layout after ID | Examples |
| --- | ---: | --- | --- |
| `00` | 9 | Eight bytes carried by a connected ping | A9, A13, B12 |
| `03` | 17 | Eight echoed ping bytes and eight responder bytes | A13, A15, B15 |
| `09` | 18 | Client GUID, eight request bytes, zero flag | A5, B7 |
| `10` | 96 | Client endpoint, two zero bytes, ten address slots, request echo, server time | A7, B9 |
| `13` | 94 | Server endpoint, ten address slots, server time echo, client time | A8, B11 |
| `15` | 1 | No additional bytes | A1677, B929 |
| `2c` | 5 | Four opaque voice bytes | A8, B11 |
| `2d` | 33 | 32 opaque voice bytes | A19, B21 |

Across A and B, all 74 connected pongs echo a preceding opposite-direction
ping. Both reliable and unreliable records carry pings. The ten address
slots in each `10` and `13` start with `04` at seven-byte intervals. Preserve
their bytes. **UNVERIFIED** — the role of each slot, the meaning of the
two zero bytes in `10`, and voice payload semantics. The only observed
`09` layout ends in zero without trailing bytes. No authenticated security
variant or password-protected RakNet handshake was captured.

## Ruzoid transport policy

The following are local limits and behavior choices. They are not claims about
the official server's defaults or undocumented behavior.

- See [transport under loss](RELIABILITY.md) for feedback, retries and rollover.
- Limit data payloads to 1,459 bytes at the largest MTU and a split message to 64 parts of at
  most 1,432 bytes each. Do not allocate a buffer based on the advertised
  count. Bound active groups and buffered ordered bodies separately. Delivery
  indices start at zero per channel. Finish reassembly before ordering.
- Keep one in-memory session per endpoint pair. Match the client GUID across
  `07` and `09`, and match the echoed token in `13` to the one sent in `10`.
  Supply the server GUID, local address slots and time bytes from the caller.
  An endpoint mismatch is unsupported in this direct IPv4 profile.
- A completed transport permits delivery of opaque `86` bodies to the caller.
  It does not authenticate a game account. Voice bytes remain opaque.
  Do not log bodies, addresses, tokens or GUIDs.
- Treat malformed input, unsupported transitions and exhausted receive budgets
  as session errors. The caller owns session lifetime and must release stale
  sessions. The `net` crate opens no sockets and starts no timers.
- The receive windows allow offsets 0–2,047 from the next new datagram
  and first missing reliable record. At most 16 groups and 32 complete waiting messages
  may coexist per peer. A channel lead of 2,048 or greater is rejected.
  The sender uses `84`, one record per datagram, zero-based indices, and at
  most 1,024 unacknowledged reliable datagrams. Retries retain bounded copies and use fresh datagram numbers.

### Address policy

The acceptance in both traces has two populated address slots using the
server port, followed by eight unspecified IPv4 addresses with port zero.
The [persistent server](../SERVER.md) advertises its bound address in the
first slot and leaves the rest unspecified. Tokens use session-relative
milliseconds in big-endian order. **UNVERIFIED** — the exact official clock
and how clients use secondary slots.

## From login to disconnect

The game envelope begins with `86` and a two-byte BE packet ordinal. Names
below are specific to this build. A plus sign marks the start of a fragmented
message. Multiple values in a cell denote separate messages.

| Message | A client → server | A server → client | B client → server | B server → client |
| --- | --- | --- | --- | --- |
| `0001` Login | 8 | — | 11 | — |
| `0004` LoadPlayerProfile | 304 | 306 | 236, 242 | 238+, 244 |
| `0002` LoginQueueRequest | 316 | 318 | 246 | 248 |
| `0000` Checksum | 351 | 353 | 285 | 287 |
| `0005` CreatePlayer | 670 | 672+ | — | — |
| `0003` LoginQueueDone | 680 | 682 | 575 | 576 |
| `0006` PlayerConnect | 689 | — | 580 | — |

The first fragmented `0075` SpawnRegion spans A21–33 and B23–35, with
12 fragments and 16,778 reassembled body bytes in each. B238–240 reassemble
a 4,028-byte profile message. A672–674 reassemble a 3,665-byte creation
response. No `0005` message appears in B. The last client record is `15`
in A1677/B929. A1678/B930 acknowledge the respective client data numbers
220 and 105. Both client consoles record exiting `IngameState`.

| Local log event | A | B |
| --- | --- | --- |
| Client accepts transport | 22:10:52.086 | 22:16:56.864 |
| Client submits Login | 22:10:52.087 | 22:16:56.867 |
| Server logs new incoming connection | 22:10:52.129 | 22:16:56.917 |
| Server receives Login | 22:10:52.148 | 22:16:56.927 |
| Server reports fully connected | 22:11:53.866 | 22:17:24.630 |
| Server logs RakNet disconnection | 22:12:22.102 | 22:17:32.625 |

Server receipt of Login to fully connected took 61.718 s in A and 27.703 s
in B. These include user interaction and loading. **UNVERIFIED** — why the
intervals differ, and whether either is typical. Use byte boundaries and logs
together. Log emission and packet capture timestamps differ.

## Reproduction

Use the private [capture directories](CAPTURE.md). For each run check
`capinfos` and the Dumpcap drop count. Export frame number, relative time,
UDP ports and UDP length with TShark as in `tools/Start-PzCapture.ps1`.
Use `udp.payload` only in private analysis memory. Identify direction by the
verified server port. Check every declared boundary against the captured byte
count. Compare ACK coverage to earlier data, count complete fragment groups,
then classify game ordinals. Keep raw traffic and logs out of Git.

Read-only local cross-checks under `.decompiled/zombie/`:

- `core/raknet/RakNetPeerInterface.java` and `UdpEngine.java` distinguish native
  receive processing from events delivered to Java. The latter handles acceptance,
  incoming connections, disconnection, voice and game dispatch.
- `network/PacketTypes.java` supplies the build-specific ordinal order and the
  game envelope. `network/packets/connection/LoginPacket.java` explains the
  version string and why the body must remain private.

The archived [RakNet message names](https://github.com/facebookarchive/RakNet/blob/master/Source/MessageIdentifiers.h)
and [protocol constant](https://github.com/facebookarchive/RakNet/blob/master/Source/RakNetVersion.h)
provide terminology only. The offsets and supported values above come from
the recorded traffic.

### Offline verification

Replaying the original captures in memory through `protocol` reproduced all
2,608 datagrams byte for byte. Running the receive path separately for each
direction released 1,926 and 792 game envelopes respectively. All 110 and
50 complete control bodies also re-encoded byte for byte. This check covered
framing, ordering and reassembly independently of the server state machine.

## Live transport evidence

On 2026-12-21 the unmodified Build 42.23.0 client joined the local
historical test endpoint with Steam disabled. The following times are local.
The source logs are the isolated client's `*_connections.txt` and Ruzoid's
rolling log. No login body is needed to reproduce this comparison.

| Time | Source | Milestone |
| --- | --- | --- |
| 22:46:11.956 | Ruzoid | First two offline requests processed |
| 22:46:11.957 | Ruzoid | Acceptance sent, waiting for incoming confirmation |
| 22:46:11.962 | Client | `connection-request-accepted` |
| 22:46:11.964 | Client | `send-packet` for Login |
| 22:46:11.968 | Ruzoid | Confirmed transport, sent ACK, reported 86-byte `86 00 01` envelope and exited successfully |
| 22:46:21.973 | Client | `connection-lost` following process exit |

This confirms the direct no-Steam handshake through the first Login envelope.
The client remained on the connecting screen until the attempt was stopped.
The [subsequent Login experiment](LOGIN.md) covers the game response up to
the first profile lookup. See [password admission](AUTHENTICATION.md) for later account checks.
**UNVERIFIED** — sustained
session behavior and world entry against Ruzoid.
