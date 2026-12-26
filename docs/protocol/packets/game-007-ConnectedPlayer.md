# ConnectedPlayer

[Packet index](README.md) · Game ID 7 · `86 00 07` · **Server → client**

Assign the local survivor an online ID and initialize the clock and player state.

The local reply to [PlayerConnect](game-006-PlayerConnect.md) releases the client's wait for an OnlineID.
For the welcome text, see [PlayerJoinChat](game-270-PlayerJoinChat.md).

## Evidence and admission

In the two unmodified no-Steam joins, [PlayerConnect](game-006-PlayerConnect.md)
at A689 and B580 was followed by the following traffic. Ordinals in this
table are decimal. A is the creation run and B the returning run.

| Message | A frame | B frame | Direction |
| --- | ---: | ---: | --- |
| ScoreboardUpdate and TimeSync | 692–693 | 582 | Server to client |
| InitPlayerChat, PlayerJoinChat, AddChatTab, PlayerConnectedToChat and Weather | 696 | 586 | Server to client |
| ServerMap (39), ordered channel 4 | 697 | 586 | Server to client |
| ConnectedPlayer (7), ordered channel 0, order 7 | 697 | 586 | Server to client |
| PlayerRole (304), ordered channel 0, order 8 | 697 | 586 | Server to client |
| Initial simulation packets and MetaData | 698 | 588 | Server to client |
| ScoreboardUpdate and GetModData | 701 | 589 | Client to server |
| SyncRadioData | 702 | 591 | Client to server |

Both ConnectedPlayer bodies occupy one 421-byte reliable ordered record
with flags `60` hex. The ordering index is transport state. A sender uses
the next index for its own channel. The preceding ServerMap has a separate
channel, so reception order across these two channels is not guaranteed.

`IngameState` waits for the local player's OnlineID to change from −1
while the connection exists. `ConnectedPacket.parse` recognizes the local
variant by its initial −1 marker, loads the clock and assigns the new ID to
the selected local player. It also sets the role, updates the client player
map and requests GetModData. A nonempty welcome message uses the chat
manager's [server channel](game-269-InitPlayerChat.md), which must already exist for that call.

The 52 role bytes are identical in the initial [ConnectionDetails](game-043-RequestData.md),
ConnectedPlayer and the subsequent PlayerRole for each captured join.
`PlayerRolePacket` resolves the role again after looking up the player.
`ServerMapPacket` updates loaded cells. Both initial maps have nine false
cell flags and no corrupt chunk entries. `ClientServerMap.isChunkLoaded`
is used by vehicle logic. Neither that map nor the follow-up role packet
is a condition of the OnlineID wait.

## Local reply layout

Offsets are decimal, half-open and relative to the complete game body.
Numeric fields use big endian. UTF strings have a signed nonnegative
16-bit **byte** count followed by UTF-8. Both captured account and display
names have six bytes. A different length shifts every following field.

| Bytes | Field and observed values |
| --- | --- |
| 0–3 | Game envelope `86 00 07` |
| 3–8 | i16 −1, local player index byte 0, i16 OnlineID 0 |
| 8–20 | f32 clock multiplier 1, i32 nights survived 0, i32 target zombies 750 |
| 20–28 | f32 previous hour (9 in A, 0 in B), f32 current hour 9 |
| 28–40 | Three i32 values for zero-based day 8, zero-based month 6 and full year 1993 |
| 40–53 | Two zero f32 values, zero i32, table-present byte 1 |
| 53–262 | Two-entry game-time table containing dynamicRadio and lastWipe, as in ConnectionDetails |
| 262–278 | i32 bare-hands item identity, then f32 X, Y and Z |
| 278–286 | UTF authenticated username |
| 286–296 | Safety enabled and previous state both true, f32 cooldown and toggle both zero |
| 296–300 | i32 cheat count zero |
| 300–352 | Ordinary user role with the same permissions as in ConnectionDetails |
| 352–358 | i32 extra flag count zero and empty UTF tag prefix |
| 358–370 | Three f32 tag color components, all 1 |
| 370–382 | f64 hours survived, zero in A and positive in B, then i32 zombie kills zero |
| 382–390 | UTF display name, equal to the username |
| 390–405 | Three f32 speech color components, followed by show-tag true, faction PvP false and auto-drink true |
| 405–409 | i32 attachment count zero |
| 409–421 | Three i32 remote levels in Sneak, Strength, Fitness order, all zero |

`GameTime.saveToPacket` uses the ordinary clock fields with a filtered
Lua table. `Safety.save`, `PlayerCheats.save` and `Role.send` account for
the four blocks after the username. The local variant omits the remote
descriptor, appearance, clothing and XP. Steam identity is absent in both
joins. The final levels differ from the client's SyncPerks values (0, 5, 5).
The server does not grant skills from the request.

## Ruzoid scope and fixtures

The encoder targets a primary survivor with a server-selected item ID,
saved position, canonical name, server clock and elapsed survival hours.
It uses the ordinary user role, initial safety state and neutral white
speech color. For the primary survivor Ruzoid uses four times the
[game connection slot](game-043-RequestData.md#capacity-and-identities) as the OnlineID.
The 0–1023 range follows the client checks in
`network.fields.character.Player` and `ConnectionPlayer`.

The world loop owns active membership and elapsed time. Ruzoid sends
the four [welcome envelopes](game-269-InitPlayerChat.md) and the local reply on ordered
channel zero. A positive delivery receipt for the local reply queues
one [visit record](../../SERVER.md#connection-history). This confirms
transport delivery only. The client must still process the reply.

`connected-new.bin` and `connected-returning.bin` retain the complete
local reply from A697 and B586 respectively. Both replace the frequency,
wipe time, bare-hands ID, coordinates, names and speech color with test
values. B also replaces the exact survival time with one eighth of an hour.
The tests compare every encoded byte against these sanitized envelopes.

**UNVERIFIED** — split-screen players, Steam
identities, nonempty equipment attachments, modified roles and live
simulation updates. The captured ordering alone does not establish
which auxiliary packets a running client can omit.

## Remote survivor

The original A and B joins have one player each. They establish the
common fields above and the [version-253 save](game-005-CreatePlayer.md#offsets-in-a672).
The separate two-player no-Steam recording M contains observer replies
in frames 3178, 3753, 3756, 7476 and 7478. Each uses reliable ordered
channel zero. The game envelopes range from 687 to 733 bytes. All five
contain five worn item visuals, the ordinary role, no attachments and
three zero remote levels. The XP blocks carry the actual starting levels.

`GameServer.sendPlayerConnected` distinguishes the owning connection
from an observer. The server introduces the newcomer to other sessions
and sends existing living survivors to the newcomer. The client skips
an introduction for an online ID already in its player map.
`ConnectedPacket` reads the following fields in no-Steam mode.

| Order | Fields |
| --- | --- |
| 1 | `86 00 07`, i16 nonnegative OnlineID. Omit the local marker, slot and clock. |
| 2 | i32 bare-hands ID, three f32 position components and UTF account name |
| 3 | SurvivorDesc, HumanVisual and ItemVisuals, each using version 253 without a version prefix |
| 4 | Safety, cheats, role and extra flags as in the local reply |
| 5 | XP starting at the trait count and ending after the perk multiplier map |
| 6 | Tag prefix and color, survival hours, kills, display name, speech color, flags, attachments and three remote perk levels as in the local layout |

The descriptor and human visual occupy adjacent spans after the 28-byte
Ruzoid save header. The descriptor contains the server's granted boosts.
`WornItems.getItemVisuals` selects the visuals for worn items.
`ItemVisuals` starts with an i16 count followed immediately by those
visuals, with no inventory IDs, item sizes or body-location labels.
Each starter garment in a Ruzoid save contains one such visual after the
registry ID, type byte, instance ID and item flags. The world dictionary
binds its full type and asset to the stored registry ID and body location.

The XP block is separate from the descriptor boosts. In Ruzoid's initial
save it follows the health and thermal state and ends before hand indices.
Only character and worn-item appearance plus verified XP travel to the
observer. A movement checkpoint changes the position in the save header
without changing these fields. A remote introduction must use the live
position, identity and role chosen by the server.

The [starting grants](game-005-CreatePlayer.md#editor-eligibility-and-starting-experience)
can make the XP block longer than the two-perk example below. Its trait
count includes automatically granted traits. Recipe names, weight and the
rest of the private save stay with the owner. The remote presentation of
a non-default profession is **UNVERIFIED** on a stock client.

The ten [safety bytes](game-023-ChangeSafety.md#authoritative-transition)
preceding the cheat flags are shared by both variants.
`ConnectedPacket` uses `Safety.save` and `load` for the two flags and
two f32 timers. The local variant carries the saved protection flag on
reconnect. Observer introductions read the remaining toggle time when
prepared. Ruzoid does not cache a running countdown for future arrivals.

### Observer fixture

The original M3753 record has these half-open byte ranges.

| Bytes | Field |
| --- | --- |
| 0–5 | Game envelope and OnlineID 4 |
| 5–31 | Bare-hands ID, XYZ and account name |
| 31–136 | Descriptor including two boosts |
| 136–225 | Human visual |
| 225–470 | Five item visuals, beginning at 227, 262, 318, 364 and 424 |
| 470–540 | Safety, cheats, role and extra flags |
| 540–622 | Traits, experience, levels and multiplier count |
| 622–687 | Tag through the three remote levels |

`connected-remote.bin` uses the anonymized character and colors from
A670 and synthetic identity, position and survival fields. The shorter
account name shifts the descriptor and following blocks two bytes earlier.
Ruzoid emits the two perk maps in grant order. The test compares whole
key/value pairs in capture order. The level list already agrees in order.
The original display name differed from the account name. Ruzoid uses
the canonical account name for both fields.

## Stock client verification

On 2026-12-22 the unmodified 42.23.0 client joined Ruzoid over loopback
with Steam disabled and an existing primary survivor. The client logged
`ReceivePlayerConnect`, displayed the configured welcome text and rendered
the survivor in the saved room. Exiting and reconnecting to the same
server released the old session and restored the character. The IP summary
gained two visits in a single row. A [clock resample](game-100-TimeSync.md)
retaining an earlier server reading had previously interrupted this flow.

With [initial lighting](game-191-ClimateManagerPacket.md) and
[position checkpoints](../../SERVER.md#position-checkpoints) enabled,
the survivor walked outside and stopped on a pavement. The last observed
[movement](game-013-PlayerUpdateReliable.md) matched the database coordinates
and the position in the version-253 save. All other save bytes were unchanged.
After both processes restarted, the same character appeared on that pavement
with matching roadside landmarks. A subsequent report adjusted the location
by about 0.04 tiles. The test did not cover a new editor submission through
this entire sequence or replication between players.

### Two stock clients on Ruzoid

On 2026-12-22 two 42.23.0 clients with Steam disabled joined the same
loopback Ruzoid process using separate test profiles. The accounts had
distinct names and two initial saves based on the same appearance, one
tile apart. Both acknowledged their local replies. Each client received
one remote introduction for the other online ID (0 or 4). Both windows
rendered the two survivors and showed their relative positions changing.
The [motion check](game-013-PlayerUpdateReliable.md#ruzoid-loopback-check)
includes the walking and pathfinding reports. When the owner of ID 0
closed its window, the remaining observer received one
[PlayerTimeout](game-105-PlayerTimeout.md) for ID 0 and stayed in the world.
The departed character disappeared from the observer's screen.

The same account reconnected to the running server, reused ID 0 and
reported the position saved at its previous departure. The observer
received one fresh introduction. Both windows again showed two survivors.
Closing the other client produced a single timeout for ID 4 at the
returning client. Both final positions matched the coordinates in the
SQLite columns and in the character saves.

This run does not exercise clothing changes or the full range of character
designs. Neither client needed to request missing identity data during
the first joint session.

[Fixture tests](../../../crates/protocol/tests/connected.rs) · [Reference joins](README.md#evidence-and-units)

The local admission calendar uses the elapsed time returned by the tick
owner when it admits this session. Restoring a saved Ruzoid world keeps
this value continuous with [SyncClock](game-106-SyncClock.md) and the
admission [lighting](game-191-ClimateManagerPacket.md). Relaunching the
server leaves the reset ID, wipe timestamp and radio frequency intact.

## Survival time

`ConnectedPacket.write` sends `getHoursSurvived()` as an f64 and the
receiver sets the corresponding player field for both local and remote
introductions. `GameTime.update` advances the online players by its
in-game delta. Ruzoid resumes the [saved hours](game-005-CreatePlayer.md#survival-and-craft-history)
and counts only published membership using the active world clock
(16 game seconds per real second). A [successful craft](game-028-SyncPlayerFields.md#completed-handcraft)
persists the same clock with its transaction. On departure, the database
worker reads the latest committed profile after outstanding jobs and
updates the hours before a subsequent login can read that slot. An abrupt
process loss can discard time since the last craft or clean departure.
Live reconnect and late-observer display remain **UNVERIFIED**.

## Current observer preferences

ConnectedPacket.write puts the three f32 speech channels after the
display-name UTF, followed by show-tag, faction-PvP and auto-drink
booleans. The tag color before hours survived is independent. A new
observer or refresh receives the committed session values from
[213](game-213-ChangeTextColor.md) and [254](game-254-FactionStats.md).
The defaults are white speech, visible tag and faction PvP off. A
departing member's next introduction uses the default faction flags.
The changed values in live introductions remain **UNVERIFIED**.
