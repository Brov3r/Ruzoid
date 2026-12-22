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

All observed counts are one. Ruzoid handles the seven-byte request and
the compact or detailed single-marker reply separately. A compact record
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

**UNVERIFIED** — Multiple markers, unseen policies, revisions after role
changes and privacy exceptions.
