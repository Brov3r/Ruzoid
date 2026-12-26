# WorldMapPlayerPosition

[Packet index](README.md#two-player-observations) · Game ID 118 · `86 00 76` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 189 | 7 | 1 | US-0 | 4130 | 45635 |
| N | Server | 816 | 18–65 | 2 | US-0 | 2732 | 47960 |

Reference: `PacketTypes.PacketType.WorldMapPlayerPosition`. Observed sizes are samples, not protocol limits.

## Interpretation

Exchange map markers. Requests have a short count and short online IDs. Replies start with a detail flag and a short count. Each record contains short ID and revision, then optional UTF username, forename, surname, access level and i32 power, followed by f32 X and Y. Detailed records end with invisible, disguised and sees-invisible flags. N4130–4132 show lookup and detail. N2732 is compact. Map visibility requires independent authorization.

All observed counts are one. The seven-byte request and compact or detailed
single-marker reply have separate fixtures. A compact record
is 18 bytes including the envelope. Full records in N are 65 bytes.
Each UTF field uses an i16 byte count. The three visibility flags are
false in all 187 full records. `GameClient.receiveWorldMapPlayerPosition`
requests details when a compact marker carries a different revision.
`GameServer.receiveWorldMapPlayerPosition` checks visibility for the
requesting connection. A decoded request alone grants no access to names.

The reference server schedules compact updates every second. It filters
both the periodic list and requested details through the same visibility
decision. It excludes dead players, the same connection and incomplete
connections. Additional checks include the viewer's `SeeWorldMap`
capability, map policy, faction, safehouse and direct visibility.
If there are no eligible subjects, no packet is sent. Spatial proximity
alone does not establish permission to disclose map coordinates.

## Map privacy

`ServerOptions.mapRemotePlayerVisibility` defaults to 1.
`GameServer.MapRemotePlayerVisibility` maps 1 to NONE, 2 to
FACTION_ONLY, 3 to FACTION_AND_VISIBLE_ONLY and 4 to ALL. Under
the default, a connection without `SeeWorldMap` has no eligible
remote subjects. Even a committed faction membership does not
permit disclosure at level 1. `GameServer.shouldSendWorldMapPlayerPosition`
also excludes the same connection in every mode.

Ruzoid grants no privileged map capability. With the default settings no
compact marker or detailed reply is due, including a self lookup.

## Faction markers

With `faction_map = true` the [public options](game-043-RequestData.md#map-visibility)
advertise mode 2. The server resolves accounts against the committed faction
roster and excludes the recipient, disconnected sessions and unrelated players.
Pending invitations and proximity have no effect. Safehouse grants are absent.
`UIWorldMap` also filters the displayed markers by faction.

Both counts are signed big-endian i16. `GameClient.receiveWorldMapPlayerPosition`
and the matching `GameServer` methods iterate the indicated records without
intervening lengths. Ruzoid limits each list to 128 distinct online IDs,
the login capacity. The client asks for the changed subset, and a response
contains only still-authorized subjects. A single flag applies to all records.
Both directions use unreliable sequenced channel 0. No packet is sent for
an empty result. Compact position changes leave the identity revision intact.
`WorldMapRemotePlayer.setPlayer` advances it when identity or permissions
change. Ruzoid starts at revision 1 and advances on reuse of an online ID.
Only ordinary, visible, undisguised characters with the `user` role and zero
capabilities are published. Names come from the validated descriptor.

**UNVERIFIED** — live multi-marker traffic, revision rollover, removal in the
stock map UI after leaving a faction and visibility modes 3 and 4.
