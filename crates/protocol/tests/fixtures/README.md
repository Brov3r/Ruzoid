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

## Game Login exchange

These are complete game envelopes from the [Login traces](../../../../docs/protocol/LOGIN.md).
The following filenames omit the `.bin` suffix. They contain no RakNet headers.

| Fixture | Frames | Redaction |
| --- | --- | --- |
| `login` | A8 third body, checked against B11 | Retain lengths, version and type. Substitute `Tester` and 60 ASCII X bytes. |
| `region` | A21–33 | Retain the first seven bytes of the joined message and zero the table. |
| `details-first`, `details-last` | A73, last record of A204 | Retain the first 17 bytes and zero all part data. |
| `details-client` | A206, B208 | Five unchanged bytes without part data. |
| `profile-zero`, `profile-one` | A304/B236, B242 | Four unchanged request bytes with slot number only. |

The zeroed payloads validate framing only. They are never supplied to a game client.

## Profile and queue fixtures

These are complete [profile exchange](../../../../docs/protocol/PROFILE.md)
envelopes after reassembly. The following names omit `.bin`.

| Fixture | Frames | Changes |
| --- | --- | --- |
| `absent-zero`, `absent-one` | A306, B244 | Unchanged, including the terminal slot index. |
| `present-zero` | B238–240 | Replace coordinates with 1.25, 2.5 and 0, the name with `Tester` and all 3,994 character bytes with zero. Keep flags, lengths and version. |
| `queue` | A316, B246 | Unchanged three-byte client request. |
| `immediate` | A318, B248 | Unchanged four-byte server response. |
| `outfits-request` | A320, B250 | Unchanged five-byte request for the first loading resource. |

Never send the inert `present-zero` fixture to the game.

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

## Login denials

The [isolated official server](../../../../docs/protocol/AUTHENTICATION.md)
returned `denied-version.bin` for synthetic 42.20.0, `denied-name.bin`
for an invalid name, `denied-empty.bin` for a missing password and
`denied-password.bin` for a mismatch on a disposable account. These are
unmodified game bodies with RakNet metadata removed. They contain no
credentials, usernames or network addresses.

## Generated world encoder references

Both joins have the same first region. `world-region.bin` contains the first
165 table bytes after the seven-byte game prefix with the first XYZ values
zeroed. `world-header.bin` is [0,90) in the reassembled ConnectionDetails
block. `world-climate.bin` is [11447,11595) in A, with zero ticks.
`world-dictionary.bin` is [11828,11869), ending before the first item.
These small framing examples contain no save data, credentials, private
settings, timestamps, account identifiers or complete world payloads.

## Initial terrain and completion

`regions-full.bin` is A363. `queue-done.bin` and `queue-done-reply.bin`
are A680 and A682. `zip-one.bin` reduces A404 to one request with synthetic
coordinates and ID. `zip-current.bin` is the stock loopback server reply
to the corresponding cached chunk request number three. See
[terrain](../../../../docs/protocol/TERRAIN.md).

## Character creation

`create-player.bin` is the sanitized 610-byte A670 submission described
in [CreatePlayer](../../../../docs/protocol/CREATE.md). A672 contributes
only small fields of the [creation reply](../../../../docs/protocol/CHARACTER.md).
The following offsets exclude the four-byte game header, except for the
header fixture itself.

| Fixture | Source | Sanitization |
| --- | --- | --- |
| `created-header.bin` | Game header and player [0,28) | Substitute synthetic coordinates |
| `created-belt.bin` | First inventory group [231,295) | Clear the instance ID |
| `created-stats.bin` | [856,1055) | Initial status and one healthy body part |
| `created-thermal.bin` | [2543,2662) | Initial body conditions and first thermal node |
| `created-skills.bin` | [3302,3501) | Starting skills and initial player flags |
| `created-equipment.bin` | [3501,3661) | Equip locations, inventory references and player tail |

The loading fixtures keep request envelopes, empty replies, framing and
isolated fields as described in [loading evidence](../../../../docs/protocol/LOADING.md#test-evidence-and-limits).
No fixture provides an inventory, player save or registry to the server.
