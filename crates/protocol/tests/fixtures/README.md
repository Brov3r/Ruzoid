# RakNet and game protocol fixtures

The capture labels A and B refer to the [two Build 42.23.0 joins](../../../../docs/protocol/packets/README.md).
Additional local experiments are identified below. No link, IP or UDP
headers are included. All offsets are zero-based.

## Initial connection probes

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

Keep the full A8 payload, raw Login fields, audio and peer identifiers private.

## Multi-peer transport and voice

The [multi-peer experiment](../../../../docs/protocol/packets/README.md#multi-peer-transport-and-voice)
used four stock 42.23.0 no-Steam client peers and the native server module
on loopback. The following samples come from the second client with server
voice disabled. Neither credentials nor audio were exchanged.

| Fixture | Source and substitutions |
| --- | --- |
| `accepted-second.bin` | First acceptance sent to the second client. Replace UDP payload offsets 15–21 and 24–109 as in `accepted.bin`. Preserve the two-byte system index at 22–23. |
| `voice-disabled-body.bin` | The complete 33-byte ordered channel-zero `2d` body. Only server voice settings follow the ID. |
| `voice-close-body.bin` | The complete one-byte ordered channel-zero `2e` body from the client after closing the voice channel. |

## Game Login exchange

These are complete game envelopes from the [Login traces](../../../../docs/protocol/packets/game-001-Login.md).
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

These are complete [profile exchange](../../../../docs/protocol/packets/game-004-LoadPlayerProfile.md)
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

See [controlled transport experiments](../../../../docs/protocol/packets/raknet-Data.md).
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

The [isolated official server](../../../../docs/protocol/packets/game-102-AccessDenied.md#local-reference-measurements)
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
[terrain](../../../../docs/protocol/packets/game-041-RequestZipList.md).

## Character creation

`create-player.bin` is the sanitized 610-byte A670 submission described
in [CreatePlayer](../../../../docs/protocol/packets/game-005-CreatePlayer.md). A672 contributes
only small fields of the [creation reply](../../../../docs/protocol/packets/game-005-CreatePlayer.md#server-reply).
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
isolated fields as described in [loading evidence](../../../../docs/protocol/packets/game-043-RequestData.md#test-evidence-and-limits).
No fixture provides an inventory, player save or registry to the server.

## World entry

The [client entry batch](../../../../docs/protocol/packets/game-006-PlayerConnect.md)
appears in A689 and B580. Each file below contains one complete game
envelope, including the ordinal. The test clock values preserve the
client echo across the request and its response.

| Fixture | Source | Sanitization |
| --- | --- | --- |
| `connect-time.bin` | A689, B580 | Replace the client nanoseconds with a synthetic value. The server word is zero. |
| `connect-time-reply.bin` | A693, B582 | Use the same synthetic echo and replace the server time. |
| `connect-time-resample.bin` | Stock 42.23.0 client with Ruzoid, loopback on 2026-12-22 | Replace both readings, preserving the previous reply's server word and the new client reading's relative order. |
| `connect-perks.bin` | A689, B580 | Retain only the slot and the three starting levels after the header. |
| `connect-perks-m3154.bin`, `connect-perks-m7443.bin` | M3154, M7443 | Fifth full server SyncPerks envelope in each frame. Replace OnlineID with 4 and retain the three bounded levels. |
| `connect-request.bin` | A689, B580 | Unchanged primary slot and grid width. |
| `connect-radio.bin` | A689, B580 | Unchanged primary slot and empty frequency count. |

The [welcome prerequisites](../../../../docs/protocol/packets/game-269-InitPlayerChat.md) are
identical in A696 and B586. `welcome-tabs.bin` declares two tab titles.
`welcome-server.bin` is the server channel membership. `welcome-tab.bin`
enables the main tab and `welcome-ready.bin` ends initialization. The
fixtures contain public settings and translation keys only. They omit
the other channel memberships, unrelated records and message text.

The two [local player replies](../../../../docs/protocol/packets/game-007-ConnectedPlayer.md#local-reply-layout)
are complete 421-byte game bodies. Both replace the radio frequency,
wipe time, bare-hands ID, coordinates, account and display names and
speech color with synthetic values. `connected-new.bin` comes from A697.
`connected-returning.bin` comes from B586 and also replaces survival
time with 0.125 hours. Neither file includes an inventory or player save.

The [climate snapshots](../../../../docs/protocol/packets/game-191-ClimateManagerPacket.md)
in `climate-clear.bin` (A698) and `climate-fog.bin` (B588) contain only the
152-byte game envelopes for subtype 0. These numeric weather observations
contain no identity, location or account fields. Transport headers and
adjacent records, including SyncPuddles, were removed.

The [position updates](../../../../docs/protocol/packets/game-013-PlayerUpdateReliable.md)
retain only the client game envelopes. Each replaces all three coordinates
with synthetic tile positions. `movement-idle.bin` comes from A710,
`movement-walk.bin` from A1640 and `movement-predict.bin` from B789.
The walking examples preserve the two different prediction types and
the measured directions, speed, distance and animation fields.

## Two simultaneous survivors

M and N refer to two private no-Steam recordings of two 42.23.0 clients
and the stock dedicated server on loopback on 2026-12-22. M covers first
arrivals, replacement and departure. N includes a reconnect, both players
in range, identity requests and relayed motion. Numbers are frames within
that recording. These fixtures contain complete game envelopes only.

| Fixture | Frames | Changes |
| --- | --- | --- |
| `connected-remote.bin` | M3753 | Replace account and display names, bare hands ID, position, hours and speech color. Substitute sanitized descriptor names, ID and appearance colors from A670. Preserve both perk map orders. |
| `player-timeout.bin`, `player-timeout-remote.bin` | M3163, M7457 | No changes. Only online IDs 0 and 4 follow the envelope. |
| `movement-zero-speed.bin`, `movement-idle-predict.bin`, `movement-short-step.bin` | M1546, M1552, M1917 | Replace all current coordinates. |
| `movement-path.bin` | M11617 | Replace current coordinates and both waypoint values. |
| `movement-idle-path.bin`, `movement-remote-idle-path.bin` | N34811 → N34813 | Replace all current and waypoint coordinates identically. Preserve the single idle variable, zero distance and slot 0 to OnlineID 4 mapping. N34830 → N34832 confirms this layout independently. |
| `movement-peer-idle.bin`, `movement-remote-idle.bin` | N4163 → N4165 | Replace coordinates identically. The server resolves local slot 0 to online ID 4. |
| `player-data-request.bin`, `player-data-request-remote.bin` | N5836, N5933 | No changes. Only online IDs 0 and 4 follow the envelope. |
| `movement-remote-walk.bin`, `movement-remote-predict.bin` | N6189 → N6193, N12435 → N12436 | Replace all current coordinates. Each pair has identical bodies in both directions. |
| `movement-remote-path.bin`, `movement-remote-idle-predict.bin` | N15489 → N15490, N16250 → N16251 | Replace all coordinates including the path waypoint. Both directions use ID 0. |

## Social messages and radio devices

The following complete M and N envelopes use the prefix `social-` and
extension `.bin`. All substitutions preserve byte counts. Account and
faction names, message bodies, radio text and broadcast codes are artificial.
Only standard channel settings, protocol flags, counts and the example
channel numbering remain where a row describes replacement fields.

| Fixture stem | Frames | Changes |
| --- | --- | --- |
| `join-general`, `join-say`, `join-shout`, `join-radio`, `join-admin` | N4122 | Standard channel settings only. The server membership matches the existing `welcome-server.bin`. |
| `join-whisper`, `join-faction` | N5504 and N5506, N35975 and N37263 | Replace both whisper participants. Faction settings have no names. Each pair was identical. |
| `say-send`, `general-send`, `general-receive` | N4769, N4929 → N4930 | Replace author and text. |
| `whisper-start`, `whisper-send`, `whisper-receive` | N5503, N5509 → N5512 | Replace both names in the request, then author and message. |
| `admin-receive`, `server-receive` | N10015, N43489 | Replace author and notice text. |
| `faction-create`, `faction-tag` | N35968, N36499 | Replace title, owner, tag and packed color as applicable. |
| `faction-invite`, `faction-accept` | N36846 → N36851, N37260 → N37262 and N37263 | Replace title, host and recipient. Each request matched its corresponding notification before sanitization. |
| `faction-initial`, `faction-tagged`, `faction-members` | N35975, N36505, N37262 | Substitute the same faction data and account aliases in each snapshot. |
| `ticket-all`, `ticket-own`, `ticket-empty` | N19559, N40557, N19567 and N40560 | Replace the nonempty account filter. Both empty results matched. |
| `ticket-create`, `ticket-list` | N40833 → N40835 | Replace author, message and assigned ticket ID. Keep the creation sentinel. |
| `equipped` | N4126 | Normalize the online ID. The equipped frequency list is empty. |
| `routes-empty-send`, `routes-empty-receive` | M3171 → M3180 | Normalize the remote ID in the response. |
| `routes-one-send`, `routes-one-receive`, `routes-two-send`, `routes-two-receive` | N93 → N94, N83 → N84 | Preserve the stock proximity frequency and distance. Replace coordinates, additional device fields and online ID. Each relay carried the original report after the ID. |
| `listen-radio`, `listen-tv` | N1057 | Substitute the two station frequencies. |
| `wave-radio`, `wave-tv` | N4293, N21638 | Replace coordinates, frequency, transmission text, codes, RGB and strength. Preserve field presence and TV selector. |
| `power` | N9 | Replace coordinates, object index and power. Preserve the device type and state selector. |

## Player state and environment

The `vitals/` and `environment/` subdirectories contain complete game
envelopes from the [two-player recordings](../../../../docs/protocol/packets/README.md#two-player-observations).
Names use the decimal ID, a lowercase run letter and the frame containing
the final fragment. For example, `167-n33.bin` contains the reassembled
record from N32–33. Where a frame carries several matching records,
each fixture keeps one complete representative.

All `vitals/` files substitute online ID 4. The exercise keys and i64
exercise timers in ID 28, the bandage type in ID 167 and the trait key in
ID 172 are synthetic. Perk names were checked against the stock perk
identifiers. The fixtures include individual state updates, never a save
file. The packet pages give the layouts for [selected statistics](../../../../docs/protocol/packets/game-027-SyncPlayerStats.md),
[selected fields](../../../../docs/protocol/packets/game-028-SyncPlayerFields.md),
[full damage](../../../../docs/protocol/packets/game-167-PlayerDamage.md),
[statistics](../../../../docs/protocol/packets/game-168-PlayerStats.md),
[health](../../../../docs/protocol/packets/game-169-PlayerHealth.md),
[injuries](../../../../docs/protocol/packets/game-170-PlayerInjuries.md),
[effects](../../../../docs/protocol/packets/game-171-PlayerEffects.md) and
[experience](../../../../docs/protocol/packets/game-172-PlayerXp.md).

All coordinates, character IDs and zombie IDs in `environment/` are
synthetic. ID 118 also replaces the revision, account, character names,
access label and power. ID 183 uses an invented sound key. ID 192
contains only the dry state and required no changes. For ID 216 the
original pair counts are retained with generated chunk coordinates.
The client and server samples of IDs 180 and 183 check that both directions
have the same representation after sanitization.

## Services and state transitions

Each `services/<id>-<run><frame>.bin` is one complete game envelope from
the run and completion frame in its name. M and N are official server
sessions. L supplies the extra player animation. The roster uses synthetic
names of equal byte length. State records use a test identity, shifted
coordinates, zeroed sitting timers and a replacement collision reference.
The state, action and cue labels are protocol tokens. The role fixture is
the ordinary user role. No administrator grant is inferred.

The `s` suffix denotes the two-player Ruzoid verification run. S1894,
S2803 and S2830 replace the state location and identity with test values.
S2803 and S2817 preserve the two fixed vocal cue names and use test ID 4.

## Pickup and container references

The `equipment/` fixtures below are complete messages from the
[stock inventory check](../../../../docs/protocol/packets/README.md#two-player-observations).
T678, T679 and T699 use transaction 8, coordinates (1200, 3400, 0),
instance 700 and OnlineID 4. The primary slot, entry sentinel, source
and destination kinds, square object index, duration and order are
preserved. The item registry key becomes 17 and all 93 bytes following
its instance ID are zeroed. No original save fields are retained.

| Frame | Game ID | File | Bytes |
| --- | ---: | --- | ---: |
| T678 | 120 | `pickup.bin` | 33 |
| T679 | 120 | `pickup-accept.bin` | 41 |
| T699 | 132 | `pickup-remove.bin` | 14 |
| T699 | 125 | `pickup-add.bin` | 116 |
| T699 | 120 | `pickup-done.bin` | 28 |

The same directory contains T3759–3903 transfers involving a schoolbag.
The three action references become 9, 10 and 11. The bag ID becomes 700,
the child moved in both directions becomes 701 and the child dropped
on the floor becomes 702. The floor and player use the replacements
above. T3768 retains the 224-byte item size, with dictionary key 17 and
217 opaque bytes zeroed. All `bag-*.bin` cases preserve the observed
durations, slots, flags and counts.

| Frames | Game ID | Files in order | Bytes |
| --- | ---: | --- | --- |
| T3759, T3760, T3768 | 120 | `bag-put`, `bag-put-accept`, `bag-put-done` | 26, 34, 34 |
| T3768 | 125 | `bag-add` | 244 |
| T3839, T3840, T3855 | 120 | `bag-take`, `bag-take-accept`, `bag-take-done` | 26, 34, 34 |
| T3855 | 126 | `bag-remove` | 16 |
| T3883, T3885, T3903 | 120 | `bag-drop`, `bag-drop-accept`, `bag-drop-done` | 34, 42, 42 |

N30288 in the next table preserves the primary slot and body kind.
Its square and static moving object index are replaced with the
synthetic target of the matching N30289 reply.

## Equipment and actions

The `equipment/` fixtures use complete game envelopes from the two
[reference recordings](../../../../docs/protocol/packets/README.md#two-player-observations).
A frame number refers to reassembly completion. The synthetic identities
use player 4, item instances starting at 700, dictionary index 17 and
action reference 7. Coordinates, clothing and appearance details, model
and script text, durations, colors, surface values and mod data are
replaced. The minus-one duration sentinel and empty slots are retained.
The bounded item payloads beyond their headers contain only zeroes.
They test outer framing without distributing a game save or item state.
Typed argument tags, lengths, group counts and optional-field presence
come from the wire. The tests never evaluate any action table.

| Game ID | Frame | File | Bytes |
| ---: | --- | --- | ---: |
| 16 | N10125 | `human.bin` | 97 |
| 16 | N10130 | `human-remote.bin` | 96 |
| 17 | N10124 | `clothing.bin` | 310 |
| 17 | N14533 | `clothing-remote.bin` | 540 |
| 18 | N10125 | `layers-weapon.bin` | 1165 |
| 18 | N10130 | `layers.bin` | 1157 |
| 19 | N558 | `clear.bin` | 13 |
| 19 | N562 | `cleared.bin` | 7 |
| 19 | N9681 | `equip.bin` | 13 |
| 19 | N9671 | `equipped.bin` | 289 |
| 19 | N9918 | `equipped-small.bin` | 92 |
| 120 | N7767 | `put.bin` | 33 |
| 120 | N7771 | `put-accept.bin` | 41 |
| 120 | N7795 | `put-done.bin` | 41 |
| 120 | N7850 | `take.bin` | 33 |
| 121 | N9096 | `cancel.bin` | 7 |
| 122 | N11126 | `action.bin` | 51 |
| 122 | N11131 | `indefinite.bin` | 15 |
| 122 | N8159 | `accepted.bin` | 15 |
| 122 | N9228 | `done.bin` | 7 |
| 122 | N9656 | `tool.bin` | 129 |
| 122 | N14498 | `body-part.bin` | 106 |
| 122 | N39079 | `object.bin` | 2882 |
| 122 | N39861 | `inventory.bin` | 2906 |
| 125 | N9649 | `add.bin` | 293 |
| 125 | N7794 | `add-world.bin` | 147 |
| 125 | N30289 | `add-body.bin` | 985 |
| 126 | N7795 | `remove.bin` | 12 |
| 126 | N7889 | `remove-world.bin` | 23 |
| 134 | N30288 | `request-body.bin` | 17 |
| 149 | N30062 | `fields.bin` | 134 |
| 149 | N9228 | `fields-page.bin` | 204 |
| 149 | N10135 | `fields-short.bin` | 122 |
| 19 | M1908 | `unassigned.bin` | 13 |
| 120 | M2330 | `drop.bin` | 30 |
| 120 | M2333 | `drop-accept.bin` | 38 |
| 120 | M2339 | `drop-done.bin` | 38 |
| 125 | M10559 | `stack.bin` | 629 |

Two additional client fixtures come from the local services run.
`unequip.bin` (ID 122, frame 2575, 94 bytes) and `unequip-cancel.bin`
(ID 121, frame 2676, seven bytes) share synthetic action reference 8.
The player and inventory instance are represented by 4 and 700. The
fixed action and key tokens, initial time 50.0, null reason and slot
zero are the verified wire fields. No item payload is present.

`equipment/wear.bin` comes from T731, a 60-byte ID 122 request sent
to the official server. Replace the reference with 9, the OnlineID
with 4 and the inventory instance with 700. The two typed arguments,
empty name and local slot are unchanged.

The `equipment/hand-*.bin` timed requests retain their six fixed keys,
time and hand selection. Each 129-byte request has synthetic reference
9, OnlineID 4 and instance 700. For the `hands-*.bin` server messages
and 13-byte client reports each pair uses independent synthetic IDs
700 and 701, dictionary indices 17 and 18 and OnlineID 4. All item
suffixes after the seven-byte identity are zero-filled. No book, card,
weapon fields, text or mod data are retained.

| Action fixture | Frame | Server fixture and frame | Report and frame |
| --- | --- | --- | --- |
| `hand-primary.bin` | T1146 | — | — |
| `hand-secondary.bin` | T1723 | `hands-pair.bin`, T1744 | `hands-pair-report.bin`, T1746 |
| — | T1787 | `hands-left.bin`, T1804 | `hands-left-report.bin`, T1805 |
| `hand-both.bin` | T2885 | `hands-shared.bin`, T2907 | `hands-shared-report.bin`, T2909 |

`equipment/rejected.bin` is the seven-byte ID 122 rejection at U1043.
Only the action reference (9) and OnlineID (4) are substituted.

## Cooperative slot recovery, consent, safety and zombie references

The `cooperative/` fixtures preserve the same recordings' complete
envelopes. The account and coordinates are synthetic. Player IDs use
test values and the zero destination in the incoming acceptance is
retained to exercise its distinct meaning from local slot zero.
Nonzero safety timers are replaced. Zombie identities are remapped per
list, retaining repetitions, order, counts and fall direction. The
empty assignment, slot grant and second recovery step carry no private
player data and keep their original fields.

| Game ID | Frame | File | Bytes |
| ---: | --- | --- | ---: |
| 8 | M3161 | `connect.bin` | 21 |
| 8 | M3166 | `ready.bin` | 7 |
| 9 | M3163 | `granted.bin` | 5 |
| 55 | M577 | `control.bin` | 7 |
| 57 | M1951 | `fall.bin` | 6 |
| 23 | N10012 | `safety.bin` | 15 |
| 23 | N10013 | `safety-remote.bin` | 15 |
| 23 | N11728 | `toggle.bin` | 15 |
| 23 | N11729 | `toggle-remote.bin` | 15 |
| 35 | N11126 | `medical-request.bin` | 7 |
| 35 | N11128 | `medical-request-remote.bin` | 7 |
| 36 | N11910 | `medical-accept.bin` | 7 |
| 36 | N11914 | `medical-accept-remote.bin` | 7 |
| 45 | N26 | `assignment.bin` | 65 |
| 45 | N107 | `repeated.bin` | 215 |
| 45 | N4156 | `empty.bin` | 5 |
| 51 | N28 | `missing.bin` | 9 |
| 57 | N29481 | `fall-nearby.bin` | 6 |

## Vehicles, square events and administrative messages

These complete N envelopes use the prefix `objects-` and extension `.bin`.
All replacements preserve packet sizes. Only the envelope header, structural
fields, masks, counts, sentinels and the command delimiter retain their
original values by design.

| Fixture stem | Frames | Changes |
| --- | --- | --- |
| `vehicle-full`, `vehicle-check` | N6009, N1 | Replace the requested vehicle ID. |
| `vehicle-mixed`, `vehicle-pair` | N46333, N46428 | Replace the two IDs with distinct test IDs in source order. |
| `no-towing`, `metadata` | N4127 | Empty lists, only zero counts follow the headers. |
| `vehicle-remove` | N5840 | Replace the vehicle ID. |
| `window`, `glass` | N558 → N561 | Replace the object index and both locations with two adjacent artificial squares. Each received body equalled its corresponding request before replacement. |
| `remove-item` | N39094 | Replace the square and object index. |
| `notice` | N40835 | Replace the entire notice with inert letters. Preserve three missing-coordinate sentinels. |
| `command` | N47384 | Preserve the UTF length and initial slash. Replace every remaining byte with punctuation. No original command text or arguments remain. |
| `inspect-start`, `inspect-stop` | N11962, N14797 | Normalize subject ID. Preserve primary slot and operation. |
| `inspect-full`, `inspect-infection`, `inspect-summary-part`, `inspect-wound`, `inspect-part`, `inspect-summary`, `inspect-bandage` | N11971, N12649, N12315, N12603, N12770, N13736, N14566 | Normalize both IDs, replace statistics, booleans and all item text. Renumber body parts after sorting by field layout. Preserve tags, lengths and terminators. |
| `halo` | N22350 | Replace player ID, text and separator. |
| `stain`, `splatter` | N10129, N30245 | Replace position, direction, effect selector and square where present. |
| `sprite`, `overlay` | M10571, M10573 | Replace coordinates, object indices, numeric sprite ID and nonempty name. Keep the four color sentinels. |
| `zone`, `claim` | N47753 → N47755, N46412 | Replace bounds, sizes, titles and online ID. Zone notification matched the request. |
| `lamp` | N15678 | Replace object reference, operating flags and all floats. Preserve the missing-bulb flag. |
| `floor` | M2339 | Use the same synthetic instance and destination as the M2330 `equipment/drop.bin` request. Replace registry ID, placement offsets, age and object index. Zero all 113 item-specific bytes. |
| `floor-short` | M10679, 86-byte envelope | Replace item and registry IDs, square, object index, placement offsets and age. Zero the 23 item-specific bytes. Both floor fixtures cover the envelope independently of item definitions. |

## Trade controls

`social-trading-request.bin` (S2002, game 261) and
`social-trading-closed.bin` (S2118, game 266) come from the Ruzoid
services run. Both client messages use primary slot zero and address
the same peer. Normalize that online ID to 4. Keep the final window
closure ordinal in S2118. Neither fixture contains item data.

## Storage yard sessions V and W

Stock 42.23.0 client requests to a local Ruzoid test world. File suffixes
refer to capture frames. Only complete game envelopes are retained.
An intent provides no evidence that the client accepted the eventual result.

| Files | Frames and sanitization |
| --- | --- |
| `equipment/station-v{202,946}.bin` | Unchanged 19-byte stationary object queries. |
| `environment/216-v936.bin`, `environment/216-w189.bin` | Original public map chunk coordinates, including the 225-entry window. |
| `equipment/bag-station.bin`, `equipment/floor-station.bin` | V236 and V386, references 9 and 12. Child 700 of bag 701 or item 702 at (1200,3401,0) enters object 1, slot 0 at (1200,3400,0). |
| `equipment/station-w{617,643}.bin` | References 2 and 3. Item 700 goes from (1201,3400,0) to (1200,3400,0), both object 1, slot 0. |
| `equipment/station-drop-w{1061,1147,1177}.bin` | References 8, 11 and 12. Item 701 goes from object 1, slot 0 at (1201,3400,0) to (1202,3401,0). |
| `equipment/carton-v{600,1158}.bin`, `equipment/chest-w978.bin` | References 9, 12 and 4. Online ID at offsets 45–46 changed to 4. Retain player slot zero, sprite, map address and cursor direction. |
| `equipment/wear-w{814,907}.bin` | Actor zero, replacement item IDs 705 and 706. |
| `services/177-v{78,96,144,156,224,354,2107,2262,2296}.bin` | Unchanged sound requests. |
| `services/87-v{2040,2041,2050}.bin`, `services/180-v2107.bin`, `services/297-v1460.bin` | Coordinates normalized to (100,100), radio to (100,103). |
| `services/146-v2320.bin`, `services/197-v721.bin` | Coordinates (100,100), label Box01 for 146. |
| `services/199-v{54,151,317}.bin` | Hotbar data without account or network identifiers. |
| `social-faction-v1557.bin` | Same-length title Oak and account ForestOwner. |
