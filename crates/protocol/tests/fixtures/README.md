# RakNet fixtures

These examples come from the [two Build 42.23.0 joins](../../../../docs/protocol/RAKNET.md).
The capture labels A and B refer to that note. No link, IP or UDP headers
are included. All offsets are zero-based.

| Fixture | Source frames | Length | Changes |
| --- | --- | ---: | --- |
| `request1.bin` | A1 and B3 | 1,464 | None. The payloads are byte-identical and contain no peer data. |
| `reply1-a.bin` | A2 | 28 | Replaced offsets 17–24 with `01 23 45 67 89 ab cd ef`. |
| `reply1-b.bin` | B4 | 28 | Replaced offsets 17–24 with `fe 10 20 30 40 50 60 00`. |

Extract the `udp.payload` field for each indicated frame with TShark and
decode the hex into bytes. Verify equality of the two probes. Replace only
the server GUIDs before saving replies. Verify the untouched prefix (0–16)
and suffix (25–27) against the original. The two artificial GUIDs exercise
byte order and preservation of zero bytes.

## Additional transport examples

Names ending in `-body` contain only the indicated inner message, including
its ID. Other examples start at the UDP payload boundary. All filenames use
the `.bin` suffix. The replacement endpoints are TEST-NET-1 addresses
`192.0.2.1:16261` (server) and `192.0.2.2:30000` (client). Each slot is
replaced with the encoded unspecified IPv4 address and port zero. The server
identifier matches `reply1-a` and the client identifier is ASCII `client01`.

| Fixture | Source | Retained fields and substitutions |
| --- | --- | --- |
| `ping`, `pong` | B1, B2 | Keep IDs and marker. Use `pingtime`, `pingtail` and the replacement server identifier. |
| `request2`, `reply2` | A3, A4 | Replace both endpoints and identifiers. Keep IDs, marker, MTU and flag. |
| `request` | A5 | Replace client identifier and time (`req-time`). |
| `ack`, `ack-range` | A6, A12 | Unchanged transport counters. |
| `accepted` | A7 | Replace client endpoint, slots and times (`req-time`, `srv-time`). |
| `incoming-body` | A8, 14–107 | Replace server endpoint, slots and times (`srv-time`, `cli-time`). |
| `voice-request-body`, `voice-reply-body` | A8, 118–122 and A19, 14–46 | Keep only IDs and zero the remaining bytes. |
| `connected-ping` | A9 | Replace time with `pingtime`. |
| `ping-pong` | A13 | Replace times with `srv-ping`, `pingtime` and `srv-time`. |
| `fragment-472`, `fragment-473`, `fragment-707` | A472, A473, A707 | Keep the 20-, 20- and 24-byte headers. Zero every body byte. |
| `disconnect` | A1677 | Unchanged counters and single-byte disconnect body. |

Never save the full A8 payload or original game, voice or identifier fields.

## Native loopback fixtures

See [controlled transport experiments](../../../../docs/protocol/RELIABILITY.md).
`ack-list`, `nack` and `nack-range` are native responses to injected gaps.
`original` and `retry` are two transmissions of one synthetic reliable record.
`sequenced`, `reliable-sequenced`, `split-sequenced` and `receipt-5` through
`receipt-7` retain the native headers and synthetic data. `kick` and
`invalid-password` contain only native control messages. `password` uses
a synthetic test secret and replacement GUID and clock.
`probe-small`, `probe-medium`, `medium-reply`, `medium-confirm` and
`medium-accepted` preserve path sizes with synthetic endpoint and GUID fields.
`already`, `full` and `incompatible` are server responses with a replacement
GUID. `failed` and `banned` are synthetic responses accepted by the native
client.
