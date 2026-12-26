# SyncPerks

[Packet index](README.md) · Game ID 209 · `86 00 d1` · **Both directions**

Report Sneak, Strength and Fitness levels for remote players.

Alongside [PlayerConnect](game-006-PlayerConnect.md) in A689/B580 the client sends a reliable unordered
16-byte envelope. A u8 local slot (0) precedes three i32 levels in the
order Sneak, Strength, Fitness.

`GameClient.sendPerks` and `GameServer.receiveSyncPerks` agree on the
order of the three integer levels. Both captures carry 0, 5 and 5.
Ruzoid bounds each level to 0 through 10, consistent with the normal
skill range in `IsoGameCharacter`. These client reports carry no
authority to change the saved character.

## Observer relay

The [two-player recording](README.md#two-player-observations) M has 18
client reports and 16 server relays. M3151 → M3154 and M7442 → M7443 each
carry eight successive reports followed by eight replies. All 16 retain
the same 12 bytes of levels in the same order within each batch. Each
server record is a separate 17-byte reliable unordered message.

| Offset | Server field |
| ---: | --- |
| 0 | Three-byte game header |
| 3 | Big-endian i16 OnlineID of the subject |
| 5 | Big-endian i32 Sneak |
| 9 | Big-endian i32 Strength |
| 13 | Big-endian i32 Fitness |

The fifth records in M3154 and M7443 carry different Strength and Fitness
levels, distinguishing their offsets. The reference server resolves the
local slot against the sender's connection and ignores absent characters.
`GameServer.receiveSyncPerks` sends the remote form to other connections.
`GameClient.receiveSyncPerks` ignores unknown or local players.

After world entry Ruzoid treats a valid report as a request to refresh
nearby observers. It reads Sneak, Strength and Fitness from the verified
[XP record](game-172-PlayerXp.md). Absent Sneak is level zero. The two
physical levels are mandatory in a Ruzoid save. Each observer must still
have the same player generation in view. The actor gets no echo.
Client-reported values neither replace the saved character nor supply
the outbound levels. Early reports cannot publish an unconfirmed player.

**UNVERIFIED** — Reports for secondary local slots and consistency of
intermediate level changes with authoritative progression.

[Fixture tests](../../../crates/protocol/tests/connect.rs) · [Reference joins](README.md#evidence-and-units)
