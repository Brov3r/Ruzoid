# Game packet registry audit

This audit compares [Build 42.23.0](VERSION.md), the [two-player captures](packets/README.md#two-player-observations),
the [tested ID list](coverage.toml) and the [running server](../SERVER.md).
It covers game messages inside RakNet. The transport has a [separate reference](packets/README.md#raknet-messages).

| Evidence | Game IDs | Interpretation |
| --- | ---: | --- |
| Registry | 306 | Ordinals 0 through 305. All linked packet settings and inline handlers resolved. |
| Documented with a dedicated page | 306 | One page per ordinal, including nested strike records. |
| With at least one tested captured form | 122 | All 122 names agree with the registry. A test may cover a single direction or subtype. |
| Source-derived, no separate captured envelope test | 184 | Includes earlier observations without a fixture and nested types counted under their parent. |

## How to read the comparison

The read-only inputs are `zombie/network/PacketTypes.java`, packet annotations
and inline handler registrations. The ID is the enum ordinal written as a big-endian
short after `86`. The table records the declared receive paths S (server), C (client)
and L (loading client). A dash means no generic callback in that path. A separate
dispatcher can still consume a packet. The declared delivery comes from the
reliability and ordering settings. The priority, rate and capability checks also
depend on the execution path. A handler flag confers no permission in Ruzoid.

Each capture cell gives **client to server / server to client**. A dash means
no observation in that direction or run group. U and R are unreliable and reliable
unordered. US and RS are sequenced. RO is reliable ordered. A suffix gives the
channel when the delivery mode uses one. The two groups separate the stock
server (M/N) from Ruzoid (L/R/S). They contain 14,023, 31,860, 1,157, 484
and 1,411 complete envelopes respectively. M and N overlap. S contained 3,639
captured UDP packets with zero drops reported by the capture interface. Counts
exclude incomplete fragments and duplicate reliable records. See the [entry
audit](ENTRY_AUDIT.md) for a narrower analysis of 8,094 envelopes.

**Test** identifies a fixture-backed codec. **Source** indicates a
[source-derived layout](../../crates/protocol/src/reference.rs) with a
separate synthetic test. IDs 153 through 158 are nested variants of 152
and cannot be decoded as standalone messages. Both tiers measure at least
one form per ID. The [coverage chart](VERSION.md#readme-packet-coverage)
uses the stronger evidence once per ID. **Used**
marks a selected live receive or send path, including validation and intentionally
empty replies. It says nothing about simulation completeness. For instance, 209
is checked without granting client-supplied levels. A server may also send data
outside the five recordings after a subsequent implementation change.
For [134](packets/game-134-RequestItemsForContainer.md), the captured corpse
request is parsed and denied. V and W confirm stationary queries, transfer
intents and selected furniture cursors. Client acceptance of direct transfers,
furniture placement and liquid updates remains **UNVERIFIED**.
The later T/U inventory checks inform the packet pages and fixture status,
without changing the original five capture columns or counts.

The 2026-12-26 post-entry runs add [terrain framing](packets/game-040-SentChunk.md#local-reference-check)
and [door and window state](packets/game-215-ChunkObjectStateResponse.md#local-reference-check).
Only the ID 40 header is original. The map bytes in the fixture are zero.
The [vehicle runs](../VEHICLES.md#driving-session) cover full and incremental
state (69–70), client motion (71–72), towing links (73–74), collision
authority requests (77), passenger position (78) and both directions of
81–83. Both 69 and 70 cover saved wrecks and the [operating sedan](../VEHICLES.md#operating-sedan).
The [Ruzoid driving session](packets/game-198-ClientCommand.md#vehicle-ignition) confirms the 27-byte keyboard start form of 198. The historical observation groups and counts remain unchanged.

## Runtime routing

The [server gate](../../crates/server/src/udp/packets.rs) checks the
entire two-byte ordinal before gameplay routing. Its sender sets follow
the S, C and L columns below with direct client handling of 40, 42 and
44. IDs 153–158 are records inside 152. Neither sender may transmit
one as a standalone action. The service delivery queue checks the
opposite direction before passing a game body to the transport.

Authentication, loading, movement and established tick routes keep
their own codecs and rate limits. After the local entry receipt,
another client form can be checked against its documented layout.
This additional check has its own budget of 64 envelopes per second
per connection, at most 2,400 bytes each. The shared field reader can
validate in place without retaining strings, binary blocks or a field
vector. No field content goes to logs. Packets for disabled systems,
privileged operations, setup and server-only forms are excluded before
structural decoding. Replayed disconnects and role changes cannot
enter the tick through this route.

A structural match alone never starts a task, grants a privilege,
publishes an update or counts as Used. Typed owner paths and explicit
refusals are described on their packet pages. Source-derived actions
without a captured fixture remain Source in the evidence table even
when the server handles them. The 110 IDs with both a fixture and a
server path include partial forms. In particular, the N captures of
[149](packets/game-149-SyncItemFields.md) contain mod data, while
live reconciliation uses the short variant for simple supplies.
The exact live form still needs a capture. Another 36 IDs have
specific server behavior based on source evidence alone.

| ID | Owner and observable behavior | Remaining evidence |
| --- | --- | --- |
| [14](packets/game-014-PlayerUpdateUnreliable.md) | The admitted primary player enters the same movement checks as 13. Observers still get the reliable form. | Unreliable client trace |
| [33](packets/game-033-PlayerDropHeldItems.md) | Drop a single root item held by one or both hands on the confirmed ground tile. Persist the profile and floor together. | Stock correction and independent simultaneous drops |
| [37](packets/game-037-RejectMedicalCheck.md) | A responder can decline an outstanding examination without sharing health. | Two-client refusal |
| [38](packets/game-038-HiddenAuthors.md) | Per-viewer hidden authors persist through the account worker. | Author visibility and correction |
| [79](packets/game-079-VehiclePassengerRequest.md), [80](packets/game-080-VehiclePassengerResponse.md) | Forward passenger chunk availability to the current driver. | Multiple client synchronization |
| [84](packets/game-084-VehicleSoundAddVehicle.md), [85](packets/game-085-VehicleSoundRemoveVehicle.md), [86](packets/game-086-VehicleSoundUpdateVehicle.md) | Publish per-listener engine sound, changes and removal. | Audibility and motion on a stock client |
| [108](packets/game-108-ServerQuit.md) | Send the shutdown notice only after a successful world and character save barrier. | Disconnect and save UI |
| [116](packets/game-116-Ping.md) | One pre-login status probe on a confirmed transport, with no account reservation. | Browser query and disconnect |
| [119](packets/game-119-WorldMap.md) | Create, replay, edit and withdraw public texture markers with ownership checks. | Client rendering, author hiding and late join |
| [123](packets/game-123-BuildAction.md), [124](packets/game-124-FishingAction.md) | [Wooden construction](../CONSTRUCTION.md) and barricades use the timed action owner. Other construction and fishing starts receive a private refusal when structurally valid. | Stock construction traffic, UI cancellation and fishing |
| [136](packets/game-136-ItemStats.md) | Check the verified hand light and privately correct battery uses. | Reported charge and displayed correction |
| [140](packets/game-140-SyncPlayerAlarmClock.md), [141](packets/game-141-SyncWorldAlarmClock.md) | Change the time or silence an owned or nearby saved alarm clock. | Clock updates and restoration |
| [142](packets/game-142-SyncExtendedPlacement.md) | Save placement and angle for eligible loose items on a confirmed square. | Rendering on revisit |
| [143](packets/game-143-SyncItemActivated.md) | Activate a held supported light and drain its charge on the game clock. | Battery and observer display |
| [147](packets/game-147-GlobalModData.md), [148](packets/game-148-GlobalModDataRequest.md) | Private negative lookup for the empty global table registry. No Lua execution or uploads. | Missing-table callback |
| [175](packets/game-175-PlayerSteppedOnGlass.md) | One eligible barefoot contact per confirmed entry onto loose glass. Damage is private and durable. | Movement ordering and stock wound display |
| [188](packets/game-188-Weather.md) | Initial legacy weather snapshot from the active world clock and dry climate. | Entry ordering and display |
| [213](packets/game-213-ChangeTextColor.md) | Speech RGB reaches eligible peers and subsequent introductions. | Color changes in the stock UI |
| [247](packets/game-247-FactionRemoveMember.md), [248](packets/game-248-FactionChangeOwner.md) | Voluntary exit, removal and ownership transfer to an online member. Rebuild the ordered roster after commit. | Roster and channel continuity on two clients |
| [250](packets/game-250-FactionChangeTitle.md), [251](packets/game-251-FactionDisband.md) | Owner-only rename and dissolution. Retire obsolete invitations and release affected grants. | Client cache and menu updates |
| [254](packets/game-254-FactionStats.md) | Session tag display and faction PvP flags. The flag does not authorize damage. | Peer preferences and refresh |
| [262](packets/game-262-AcceptTrading.md), [263](packets/game-263-RejectTrading.md) | An accepted invitation opens one generation-bound pair. A refusal clears the invitation. | Two-client acceptance and rejection |
| [264](packets/game-264-TradingUIAddItem.md), [265](packets/game-265-TradingUIRemoveItem.md) | Relay eligible root offers and withdrawals from the authoritative inventory. Clear both seals on edit. | Two-client agreement and settlement |
| [271](packets/game-271-PlayerLeaveChat.md), [278](packets/game-278-PlayerNotFound.md) | Remove a lost faction or whisper channel and privately report missing whisper recipients. | Client cleanup during rapid disconnects |
| [298](packets/game-298-BodyPartSync.md) | Report committed bandage changes privately. Keep the full body correction. | Partial update and treatment UI |

In total, 146 IDs have some runtime behavior. For [81–83](../VEHICLES.md#seat-conflicts),
the running sedan supports entry, switching, exit and conflict corrections. The server
uses [21](packets/game-021-HaloText.md#trade-partner-departure) to explain
a partner disconnect. The captured ID does not establish this trigger.

The 36 source-derived paths above are **UNVERIFIED** with a live stock client. Neither
the structural checks for other forms nor the blocked requests are
counted as complete gameplay. A packet ID can cover multiple subtypes.

## Mismatches and omissions

* **Dispatch.** `GameClient` routes terrain data directly to `WorldStreamer`
  before ordinary handling. IDs 40 and 42 arrive at the client even though their
  generic handler masks omit it. The direct handler in GameClient also routes ID 44.
  The client cancellation form of 42 is **UNVERIFIED**. Do not decode both
  directions as a server reply.
* **Delivery.** The stock runs include R and U for 46, 48 and 62, RO-0 in the
  server direction of 144 and RS-0 for the reply to 186. The exact conditions
  for changing modes remain **UNVERIFIED**. The initial chat messages 269,
  270, 275 and 277 used R on the reference server. Ruzoid uses RO-0 for startup
  ordering before local entry. The private join is a separate path.
* **Direction.** Both handler paths exist but the recordings show only
  client requests for 57, 261 and 266 and only server deliveries for 27, 126,
  172, 191, 205, 211, 214, 223, 292 and 295. Reverse forms remain
  **UNVERIFIED**. Permission and authority must be checked independently.
* **Entry and movement.** The 50-byte waypoint variant of 13 with a single
  idle-speed variable was previously discarded. N34811 and N34830 verify it
  alongside the 55-byte form. Refreshes after 15 also need equipment, state
  and injuries. Silent players, death and slot-zero replacement require
  separate lifecycle work. See the [entry audit](ENTRY_AUDIT.md).
* **Player interaction.** S1804, S1806, S1828 and S1830 demonstrate the two
  directions of consent (35, 36). The client also attempted examination
  updates (24, S1916 and S1960). Ruzoid now uses consent for inspection,
  owner snapshots for health and XP, and a private 167 on a bare-handed
  timed window impact. A saved injury persists with that window change.
  Decline 37 and the treatment path are **UNVERIFIED**. The server checks
  horizontal distance on each axis and vertical separation before consent.
  IDs 8 and 9 refuse occupied or disabled slots. Denial rendering, secondary slots and respawn need live checks. Safety 23
  uses a server timer. Combat lockouts require verified player hits.
  The [solo checks](SOLO.md) add a targetless shove with collision check
  173 and miss report 152. Strike 153 occurs inside 152, so the coverage
  count credits only the envelope. Neither report supplies authority to
  damage a target.
* **Presentation and time.** 55 selects a zombie target. Ownership transfers
  and corpse simulation need additional state. For 177 the extra byte after
  zero flags in 15 records remains **UNVERIFIED**. 297 supports an empty or validated nearby
  route. Multiple devices require authoritative equipment. The periodic
  clock and dry puddles (106, 192) run every ten active seconds. A separate
  ten-game-minute timer refreshes 191. The calendar persists across
  restarts and seeds a dry weather cycle. Storms remain **UNVERIFIED**.
* **Chat.** Say S1482–1484, General S1616–1618 and Shout S2803–2808,
  S2817–2819 confirm delivery to the other client. N5504 and N5506 also
  show tab activation during private chat. A reconnect retires the server
  membership. Client cleanup via 271 or 278 remains **UNVERIFIED**.
* **Inventory.** S608 and S2575 requested garment removal. Cancellations
  followed at S816 and S2676. A transfer could not begin without the timed
  action reply. The stock floor sequence M2330–2339 is 120, 120, 126, 129,
  120. It creates a world object. Sending 125 to a floor destination would
  misrepresent the exchange. See [server limits](../SERVER.md#inventory-and-items-on-the-floor).
  [T and U](packets/README.md#two-player-observations) add wearing,
  pickup, secondary and shared hand selection, bag moves and a timed
  rejection. Partial clothing, the last worn item, visual-only equipment,
  contested transfers, transfer refusal, large groups and arbitrary item
  fields still need fixtures or authoritative state.
* **Progression.** The observer form of 209 is distinct from the report,
  as verified in M3154 and M7443. IDs 167–169 and 171–172 use saved
  values in periodic private updates. Treatment and crafting update 27 and 28. Injury motion (170) is restricted to known interiors and supported gait. Full statistics, needs and ongoing effects need additional state.

## Recommended implementation order

1. **Verify the inventory loop.** Repeat removal, drop, contested pickup
   and wear on two stock clients against Ruzoid. Check appearance and
   ownership after a restart. Capture a failed transfer and verify unload
   and revisit behavior for stationary storage and [carton moves](../CARTONS.md). Check both windows and inventory receipts after a sealed trade. IDs 262–265 and the completion forms of 266 remain **UNVERIFIED**.
2. **Use existing confirmed forms.** Add stationary player refresh and fuller
   responses to 15 as authoritative state becomes available. Faction create,
   invite, accept, tag and sync (252, 245, 246, 249, 253) already have fixtures.
   Check founding, invitations, membership, tags and channel permissions
   with two stock clients. Worker and tick tests cover these paths locally.
3. **Build state before exposing effects.** Implement health and progression
   before granting examination, skill or damage effects. Apply map privacy to
   118 and verify the public subset of 119. Keep scanned [base coverage](packets/game-039-ServerMap.md#live-grid-updates)
   distinct from revisioned chunk delivery. Establish per-square identities
   and chunk revisions before serving changed terrain through 40.

## All registry entries

### IDs 0–49

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 0 | [Checksum](packets/game-000-Checksum.md) | SCL | RO-0 | RO-0 / RO-0 | – | Source | – |
| 1 | [Login](packets/game-001-Login.md) | S | RO-0 | RO-0 / – | RO-0 / – | Test | Used |
| 2 | [LoginQueueRequest](packets/game-002-LoginQueueRequest.md) | SL | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 3 | [LoginQueueDone](packets/game-003-LoginQueueDone.md) | SL | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 4 | [LoadPlayerProfile](packets/game-004-LoadPlayerProfile.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 5 | [CreatePlayer](packets/game-005-CreatePlayer.md) | SCL | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 6 | [PlayerConnect](packets/game-006-PlayerConnect.md) | S | RO-0 | RO-0 / – | RO-0 / – | Test | Used |
| 7 | [ConnectedPlayer](packets/game-007-ConnectedPlayer.md) | C | RO-0 | – / RO-0 | – / RO-0 | Test | Used |
| 8 | [ConnectCoop](packets/game-008-ConnectCoop.md) | S | R | R / – | – | Test | Used |
| 9 | [ConnectedCoop](packets/game-009-ConnectedCoop.md) | C | R | – / R | – | Test | Used |
| 10 | [GoogleAuthKey](packets/game-010-GoogleAuthKey.md) | SCL | R | – | – | Source | – |
| 11 | [GoogleAuth](packets/game-011-GoogleAuth.md) | S | R | – | – | Source | – |
| 12 | [GoogleAuthRequest](packets/game-012-GoogleAuthRequest.md) | L | R | – | – | Source | – |
| 13 | [PlayerUpdateReliable](packets/game-013-PlayerUpdateReliable.md) | SC | RO-5 | RO-5 / RO-5 | RO-5 / RO-5 | Test | Used |
| 14 | [PlayerUpdateUnreliable](packets/game-014-PlayerUpdateUnreliable.md) | SC | US-5 | – | – | Source | – |
| 15 | [PlayerDataRequest](packets/game-015-PlayerDataRequest.md) | S | R | R / – | – | Test | Used |
| 16 | [HumanVisual](packets/game-016-HumanVisual.md) | SC | R | R / R | – | Test | Used |
| 17 | [SyncClothing](packets/game-017-SyncClothing.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 18 | [SyncVisuals](packets/game-018-SyncVisuals.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 19 | [Equip](packets/game-019-Equip.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 20 | [AddXPMultiplier](packets/game-020-AddXPMultiplier.md) | C | R | – | – | Source | – |
| 21 | [HaloText](packets/game-021-HaloText.md) | C | R | – / R | – | Test | Used |
| 22 | [PlayerDeath](packets/game-022-PlayerDeath.md) | C | RO-0 | – / RO-0 | – | Source | – |
| 23 | [ChangeSafety](packets/game-023-ChangeSafety.md) | SC | R | R / R | – | Test | Used |
| 24 | [BodyDamageUpdate](packets/game-024-BodyDamageUpdate.md) | SC | R | R / R | R / – | Test | Used |
| 25 | [GameCharacterAttachedItem](packets/game-025-GameCharacterAttachedItem.md) | SC | R | – | – | Source | – |
| 26 | [VariableSync](packets/game-026-VariableSync.md) | SCL | RO-0 | – | – | Source | – |
| 27 | [SyncPlayerStats](packets/game-027-SyncPlayerStats.md) | SC | R | – / R | – | Test | Used |
| 28 | [SyncPlayerFields](packets/game-028-SyncPlayerFields.md) | C | R | – / R | – | Test | Used |
| 29 | [ForageItemFound](packets/game-029-ForageItemFound.md) | S | R | – | – | Source | – |
| 30 | [ForageRequestZone](packets/game-030-ForageRequestZone.md) | S | R | – | – | Source | – |
| 31 | [ForagePool](packets/game-031-ForagePool.md) | C | R | – | – | Source | – |
| 32 | [ForageSpot](packets/game-032-ForageSpot.md) | S | R | – | – | Source | – |
| 33 | [PlayerDropHeldItems](packets/game-033-PlayerDropHeldItems.md) | S | RO-1 | – | – | Source | – |
| 34 | [ClothingWetness](packets/game-034-ClothingWetness.md) | C | R | – | – | Source | – |
| 35 | [RequestMedicalCheck](packets/game-035-RequestMedicalCheck.md) | SC | R | R / R | R / R | Test | Used |
| 36 | [AcceptMedicalCheck](packets/game-036-AcceptMedicalCheck.md) | SC | R | R / R | R / R | Test | Used |
| 37 | [RejectMedicalCheck](packets/game-037-RejectMedicalCheck.md) | S | R | – | – | Source | – |
| 38 | [HiddenAuthors](packets/game-038-HiddenAuthors.md) | SC | RO-0 | – | – | Source | – |
| 39 | [ServerMap](packets/game-039-ServerMap.md) | CL | RO-4 | – / RO-4 | – | Test | Used |
| 40 | [SentChunk](packets/game-040-SentChunk.md) | – | R | – / R | – | Test | – |
| 41 | [RequestZipList](packets/game-041-RequestZipList.md) | S | R | R / – | R / – | Test | Used |
| 42 | [NotRequiredInZip](packets/game-042-NotRequiredInZip.md) | S | R | – | – / R | Test | Used |
| 43 | [RequestData](packets/game-043-RequestData.md) | SCL | R | R / R | R / R | Test | Used |
| 44 | [ChunkNotReady](packets/game-044-ChunkNotReady.md) | – | R | – | – | Source | – |
| 45 | [ZombieList](packets/game-045-ZombieList.md) | C | U | – / U | – | Test | – |
| 46 | [ZombieSimulationUnreliable](packets/game-046-ZombieSimulationUnreliable.md) | S | U | R, U / – | – | Source | – |
| 47 | [ZombieSimulationReliable](packets/game-047-ZombieSimulationReliable.md) | S | R | R / – | – | Source | – |
| 48 | [ZombieSynchronizationUnreliable](packets/game-048-ZombieSynchronizationUnreliable.md) | C | U | – / R, U | – | Source | – |
| 49 | [ZombieSynchronizationReliable](packets/game-049-ZombieSynchronizationReliable.md) | C | R | – / R | – | Source | – |

### IDs 50–99

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 50 | [ZombieDeleteOnClient](packets/game-050-ZombieDeleteOnClient.md) | C | R | – | – | Source | – |
| 51 | [ZombieRequest](packets/game-051-ZombieRequest.md) | S | R | R / – | – | Test | – |
| 52 | [ZombieStagger](packets/game-052-ZombieStagger.md) | SC | RO-0 | RO-0 / RO-0 | – | Source | – |
| 53 | [ZombieDeath](packets/game-053-ZombieDeath.md) | C | RO-0 | – / RO-0 | – | Source | – |
| 54 | [SlowFactor](packets/game-054-SlowFactor.md) | C | R | – | – | Source | – |
| 55 | [ZombieControl](packets/game-055-ZombieControl.md) | C | R | – / R | – | Test | – |
| 56 | [Thump](packets/game-056-Thump.md) | SC | R | R / R | – | Source | – |
| 57 | [ZombieFall](packets/game-057-ZombieFall.md) | SC | RO-0 | RO-0 / – | – | Test | – |
| 58 | [AnimalCommand](packets/game-058-AnimalCommand.md) | SC | RO-1 | – | – | Source | – |
| 59 | [AnimalOwnership](packets/game-059-AnimalOwnership.md) | C | RO-7 | – | – | Source | – |
| 60 | [AnimalPacket](packets/game-060-AnimalPacket.md) | SC | U | – | – | Source | – |
| 61 | [AnimalUpdateReliable](packets/game-061-AnimalUpdateReliable.md) | SC | R | R / R | – | Source | – |
| 62 | [AnimalUpdateUnreliable](packets/game-062-AnimalUpdateUnreliable.md) | SC | U | – / R, U | – | Source | – |
| 63 | [AnimalEvent](packets/game-063-AnimalEvent.md) | SC | R | – | – | Source | – |
| 64 | [AnimalDeath](packets/game-064-AnimalDeath.md) | C | RO-0 | – | – | Source | – |
| 65 | [AnimalTracks](packets/game-065-AnimalTracks.md) | SC | R | – | – | Source | – |
| 66 | [AddTrack](packets/game-066-AddTrack.md) | C | R | – | – | Source | – |
| 67 | [ManageAnimalTrackOnWorldMap](packets/game-067-ManageAnimalTrackOnWorldMap.md) | C | R | – / R | – | Source | – |
| 68 | [VehicleRequest](packets/game-068-VehicleRequest.md) | S | R | R / – | – | Test | Used |
| 69 | [VehicleFullUpdate](packets/game-069-VehicleFullUpdate.md) | C | RO-0 | – / RO-0 | – | Test | Used |
| 70 | [VehicleUpdate](packets/game-070-VehicleUpdate.md) | C | RO-0 | – / RO-0 | – | Test | Used |
| 71 | [VehiclePhysicsReliable](packets/game-071-VehiclePhysicsReliable.md) | SC | R | – | – | Test | Used |
| 72 | [VehiclePhysicsUnreliable](packets/game-072-VehiclePhysicsUnreliable.md) | SC | U | – | – | Test | Used |
| 73 | [VehicleTowingAttach](packets/game-073-VehicleTowingAttach.md) | C | RO-0 | – | – | Test | – |
| 74 | [VehicleTowingDetach](packets/game-074-VehicleTowingDetach.md) | C | RO-0 | – | – | Test | – |
| 75 | [VehicleTowingState](packets/game-075-VehicleTowingState.md) | C | R | – / R | – | Test | Used |
| 76 | [VehicleRemove](packets/game-076-VehicleRemove.md) | C | RO-0 | – / RO-0 | – | Test | Used |
| 77 | [VehicleCollide](packets/game-077-VehicleCollide.md) | S | R | – | – | Test | Used |
| 78 | [VehiclePassengerPosition](packets/game-078-VehiclePassengerPosition.md) | SC | R | – | – | Test | Used |
| 79 | [VehiclePassengerRequest](packets/game-079-VehiclePassengerRequest.md) | S | R | – | – | Source | – |
| 80 | [VehiclePassengerResponse](packets/game-080-VehiclePassengerResponse.md) | C | R | – | – | Source | – |
| 81 | [VehicleEnter](packets/game-081-VehicleEnter.md) | SC | RO-0 | – | – | Test | Used |
| 82 | [VehicleExit](packets/game-082-VehicleExit.md) | SC | RO-0 | – | – | Test | Used |
| 83 | [VehicleSwitchSeat](packets/game-083-VehicleSwitchSeat.md) | SC | RO-0 | – | – | Test | Used |
| 84 | [VehicleSoundAddVehicle](packets/game-084-VehicleSoundAddVehicle.md) | CL | R | – | – | Source | – |
| 85 | [VehicleSoundRemoveVehicle](packets/game-085-VehicleSoundRemoveVehicle.md) | CL | R | – | – | Source | – |
| 86 | [VehicleSoundUpdateVehicle](packets/game-086-VehicleSoundUpdateVehicle.md) | CL | R | – | – | Source | – |
| 87 | [State](packets/game-087-State.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 88 | [Helicopter](packets/game-088-Helicopter.md) | C | R | – | – | Source | – |
| 89 | [SmashWindow](packets/game-089-SmashWindow.md) | SC | R | R / R | – | Test | Used |
| 90 | [EatFood](packets/game-090-EatFood.md) | SC | R | – / R | – | Source | – |
| 91 | [Drink](packets/game-091-Drink.md) | S | R | – | – | Source | – |
| 92 | [BurnCorpse](packets/game-092-BurnCorpse.md) | S | R | – | – | Source | – |
| 93 | [SneezeCough](packets/game-093-SneezeCough.md) | C | U | – | – | Source | – |
| 94 | [AddBlood](packets/game-094-AddBlood.md) | C | R | – / R | – | Test | Used |
| 95 | [RemoveBlood](packets/game-095-RemoveBlood.md) | SC | R | – | – | Source | – |
| 96 | [WakeUpPlayer](packets/game-096-WakeUpPlayer.md) | SC | R | – | – | Source | – |
| 97 | [EatBody](packets/game-097-EatBody.md) | SC | R | R / R | – | Source | – |
| 98 | [ReadAnnotedMap](packets/game-098-ReadAnnotedMap.md) | S | R | – | – | Source | – |
| 99 | [ZombieHelmetFalling](packets/game-099-ZombieHelmetFalling.md) | C | R | – | – | Source | – |

### IDs 100–149

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 100 | [TimeSync](packets/game-100-TimeSync.md) | SCL | R | R / R | R / R | Test | Used |
| 101 | [SetMultiplier](packets/game-101-SetMultiplier.md) | C | R | – | – | Source | – |
| 102 | [AccessDenied](packets/game-102-AccessDenied.md) | L | R | – | – | Test | Used |
| 103 | [StartPause](packets/game-103-StartPause.md) | C | RO-0 | – | – | Source | – |
| 104 | [StopPause](packets/game-104-StopPause.md) | C | RO-0 | – | – | Source | – |
| 105 | [PlayerTimeout](packets/game-105-PlayerTimeout.md) | CL | R | – / R | – / R | Test | Used |
| 106 | [SyncClock](packets/game-106-SyncClock.md) | CL | R | – / R | – / R | Test | Used |
| 107 | [SandboxOptions](packets/game-107-SandboxOptions.md) | SC | R | R / R | – | Source | – |
| 108 | [ServerQuit](packets/game-108-ServerQuit.md) | C | R | – | – | Source | – |
| 109 | [MessageForAdmin](packets/game-109-MessageForAdmin.md) | C | R | – / R | – | Test | – |
| 110 | [MetaData](packets/game-110-MetaData.md) | CL | R | – / R | – | Test | Used |
| 111 | [MetaGrid](packets/game-111-MetaGrid.md) | C | R | – | – | Source | – |
| 112 | [WorldMessage](packets/game-112-WorldMessage.md) | S | R | – | – | Source | – |
| 113 | [ReceiveCommand](packets/game-113-ReceiveCommand.md) | S | RO-0 | RO-0 / – | – | Test | Used |
| 114 | [ReloadOptions](packets/game-114-ReloadOptions.md) | C | R | – / R | – | Source | – |
| 115 | [Kicked](packets/game-115-Kicked.md) | CL | R | – | – | Source | – |
| 116 | [Ping](packets/game-116-Ping.md) | SCL | U | – | – | Source | – |
| 117 | [SpawnRegion](packets/game-117-SpawnRegion.md) | CL | R | – / R | – / R | Test | Used |
| 118 | [WorldMapPlayerPosition](packets/game-118-WorldMapPlayerPosition.md) | SC | US-0 | US-0 / US-0 | – | Test | Used |
| 119 | [WorldMap](packets/game-119-WorldMap.md) | SCL | R | – | – | Source | – |
| 120 | [ItemTransaction](packets/game-120-ItemTransaction.md) | SC | RO-1 | RO-1 / RO-1 | – | Test | Used |
| 121 | [GeneralAction](packets/game-121-GeneralAction.md) | S | RO-1 | RO-1 / – | RO-1 / – | Test | Used |
| 122 | [NetTimedAction](packets/game-122-NetTimedAction.md) | SC | RO-1 | RO-1 / RO-1 | RO-1 / – | Test | Used |
| 123 | [BuildAction](packets/game-123-BuildAction.md) | SC | RO-1 | – | – | Source | – |
| 124 | [FishingAction](packets/game-124-FishingAction.md) | SC | RO-1 | – | – | Source | – |
| 125 | [AddInventoryItemToContainer](packets/game-125-AddInventoryItemToContainer.md) | C | RO-1 | – / RO-1 | – | Test | Used |
| 126 | [RemoveInventoryItemFromContainer](packets/game-126-RemoveInventoryItemFromContainer.md) | SC | RO-1 | – / RO-1 | – | Test | Used |
| 127 | [ReplaceInventoryItemInContainer](packets/game-127-ReplaceInventoryItemInContainer.md) | C | RO-1 | – | – | Source | – |
| 128 | [SyncItemDelete](packets/game-128-SyncItemDelete.md) | C | RO-1 | – | – | Source | – |
| 129 | [AddItemToMap](packets/game-129-AddItemToMap.md) | C | RO-1 | – / RO-1 | – | Test | Used |
| 130 | [AddObjectToMap](packets/game-130-AddObjectToMap.md) | SC | RO-1 | – | – | Source | – |
| 131 | [AddCorpseToMap](packets/game-131-AddCorpseToMap.md) | C | RO-0 | – | – | Source | – |
| 132 | [RemoveItemFromSquare](packets/game-132-RemoveItemFromSquare.md) | C | RO-1 | – / RO-1 | – | Test | Used |
| 133 | [RemoveCorpseFromMap](packets/game-133-RemoveCorpseFromMap.md) | SC | R | – | – | Source | – |
| 134 | [RequestItemsForContainer](packets/game-134-RequestItemsForContainer.md) | S | R | R / – | – | Test | Used |
| 135 | [RemoveContestedItemsFromInventory](packets/game-135-RemoveContestedItemsFromInventory.md) | C | R | – | – | Source | – |
| 136 | [ItemStats](packets/game-136-ItemStats.md) | SC | RO-0 | – / RO-0 | – | Source | – |
| 137 | [AddBrokenGlass](packets/game-137-AddBrokenGlass.md) | SC | R | R / R | – | Test | Used |
| 138 | [AddExplosiveTrap](packets/game-138-AddExplosiveTrap.md) | C | R | – | – | Source | – |
| 139 | [SledgehammerDestroy](packets/game-139-SledgehammerDestroy.md) | SC | R | – | – | Source | – |
| 140 | [SyncPlayerAlarmClock](packets/game-140-SyncPlayerAlarmClock.md) | SC | R | – | – | Source | – |
| 141 | [SyncWorldAlarmClock](packets/game-141-SyncWorldAlarmClock.md) | SC | R | – | – | Source | – |
| 142 | [SyncExtendedPlacement](packets/game-142-SyncExtendedPlacement.md) | SC | R | – | – | Source | – |
| 143 | [SyncItemActivated](packets/game-143-SyncItemActivated.md) | SC | RO-1 | – | – | Source | – |
| 144 | [GlobalObjects](packets/game-144-GlobalObjects.md) | SC | R | R / RO-0 | – | Source | – |
| 145 | [ReceiveModData](packets/game-145-ReceiveModData.md) | SC | R | – | – | Source | – |
| 146 | [ReceiveContainerModData](packets/game-146-ReceiveContainerModData.md) | SC | R | – | – | Test | Used |
| 147 | [GlobalModData](packets/game-147-GlobalModData.md) | SC | R | – | – | Source | – |
| 148 | [GlobalModDataRequest](packets/game-148-GlobalModDataRequest.md) | S | R | – | – | Source | – |
| 149 | [SyncItemFields](packets/game-149-SyncItemFields.md) | SC | R | R / R | – | Test | Used |

### IDs 150–199

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 150 | [SyncItemModData](packets/game-150-SyncItemModData.md) | C | R | – | – | Source | – |
| 151 | [SyncHandWeaponFields](packets/game-151-SyncHandWeaponFields.md) | C | R | – | – | Source | – |
| 152 | [PlayerHit](packets/game-152-PlayerHit.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / – | Test | Used |
| 153 | [PlayerHitSquare](packets/game-153-PlayerHitSquare.md) | – | RO-0 | – | – | Source | – |
| 154 | [PlayerHitObject](packets/game-154-PlayerHitObject.md) | – | RO-0 | – | – | Source | – |
| 155 | [PlayerHitVehicle](packets/game-155-PlayerHitVehicle.md) | – | RO-0 | – | – | Source | – |
| 156 | [PlayerHitZombie](packets/game-156-PlayerHitZombie.md) | – | RO-0 | – | – | Source | – |
| 157 | [PlayerHitPlayer](packets/game-157-PlayerHitPlayer.md) | – | RO-0 | – | – | Source | – |
| 158 | [PlayerHitAnimal](packets/game-158-PlayerHitAnimal.md) | – | RO-0 | – | – | Source | – |
| 159 | [ZombieHitPlayer](packets/game-159-ZombieHitPlayer.md) | SC | RO-0 | RO-0 / – | – | Source | – |
| 160 | [AnimalHitPlayer](packets/game-160-AnimalHitPlayer.md) | C | RO-0 | – | – | Source | – |
| 161 | [AnimalHitAnimal](packets/game-161-AnimalHitAnimal.md) | C | RO-0 | – | – | Source | – |
| 162 | [AnimalHitThumpable](packets/game-162-AnimalHitThumpable.md) | C | RO-0 | – | – | Source | – |
| 163 | [ZombieHitThumpable](packets/game-163-ZombieHitThumpable.md) | SC | RO-0 | RO-0 / RO-0 | – | Source | – |
| 164 | [VehicleHitZombie](packets/game-164-VehicleHitZombie.md) | SC | RO-0 | – | – | Source | – |
| 165 | [VehicleHitPlayer](packets/game-165-VehicleHitPlayer.md) | SC | RO-0 | – | – | Source | – |
| 166 | [VehicleHitAnimal](packets/game-166-VehicleHitAnimal.md) | S | RO-0 | – | – | Source | – |
| 167 | [PlayerDamage](packets/game-167-PlayerDamage.md) | C | RO-10 | – / RO-10 | – | Test | Used |
| 168 | [PlayerStats](packets/game-168-PlayerStats.md) | C | RO-12 | – / RO-12 | – | Test | Used |
| 169 | [PlayerHealth](packets/game-169-PlayerHealth.md) | C | RO-14 | – / RO-14 | – | Test | Used |
| 170 | [PlayerInjuries](packets/game-170-PlayerInjuries.md) | C | RO-9 | – / RO-9 | – | Test | Used |
| 171 | [PlayerEffects](packets/game-171-PlayerEffects.md) | C | RO-13 | – / RO-13 | – | Test | Used |
| 172 | [PlayerXp](packets/game-172-PlayerXp.md) | SC | RO-11 | – / RO-11 | – | Test | Used |
| 173 | [AttackCollisionCheckPacket](packets/game-173-AttackCollisionCheckPacket.md) | S | RO-0 | RO-0 / – | RO-0 / – | Test | Used |
| 174 | [PlayerEmptyShot](packets/game-174-PlayerEmptyShot.md) | SC | U | – | – | Source | – |
| 175 | [PlayerSteppedOnGlass](packets/game-175-PlayerSteppedOnGlass.md) | S | R | – | – | Source | – |
| 176 | [HitStatistic](packets/game-176-HitStatistic.md) | C | R | – | – | Source | – |
| 177 | [PlaySound](packets/game-177-PlaySound.md) | SC | R | R / R | R / R | Test | Used |
| 178 | [RangedWeaponSound](packets/game-178-RangedWeaponSound.md) | SC | R | – | – | Source | – |
| 179 | [LoopedRangedWeaponSound](packets/game-179-LoopedRangedWeaponSound.md) | SC | R | – | – | Source | – |
| 180 | [WorldSoundPacket](packets/game-180-WorldSoundPacket.md) | SC | R | R / R | R / – | Test | Used |
| 181 | [AddAmbient](packets/game-181-AddAmbient.md) | C | R | – | – | Source | – |
| 182 | [ZombieSound](packets/game-182-ZombieSound.md) | C | R | – | – | Source | – |
| 183 | [PlayWorldSound](packets/game-183-PlayWorldSound.md) | SC | R | R / R | – | Test | Used |
| 184 | [StopSound](packets/game-184-StopSound.md) | SC | R | R / R | R / R | Test | Used |
| 185 | [PlaySoundEveryPlayer](packets/game-185-PlaySoundEveryPlayer.md) | C | R | – | – | Source | – |
| 186 | [Statistics](packets/game-186-Statistics.md) | SC | US-0 | US-0 / RS-0 | – | Source | – |
| 187 | [ScoreboardUpdate](packets/game-187-ScoreboardUpdate.md) | SC | R | R / R | R / R | Test | Used |
| 188 | [Weather](packets/game-188-Weather.md) | C | R | – / R | – | Source | – |
| 189 | [StartRain](packets/game-189-StartRain.md) | C | R | – | – | Source | – |
| 190 | [StopRain](packets/game-190-StopRain.md) | C | R | – | – | Source | – |
| 191 | [ClimateManagerPacket](packets/game-191-ClimateManagerPacket.md) | SC | R | – / R | – / R | Test | Used |
| 192 | [SyncPuddles](packets/game-192-SyncPuddles.md) | C | R | – / R | – / R | Test | Used |
| 193 | [IsoRegionServerPacket](packets/game-193-IsoRegionServerPacket.md) | C | R | – / R | – | Source | – |
| 194 | [IsoRegionClientRequestFullUpdate](packets/game-194-IsoRegionClientRequestFullUpdate.md) | S | R | R / – | R / – | Test | Used |
| 195 | [SyncNonPvpZone](packets/game-195-SyncNonPvpZone.md) | SC | R | R / R | – | Test | – |
| 196 | [SyncThumpable](packets/game-196-SyncThumpable.md) | SC | R | – | – | Source | – |
| 197 | [SyncIsoObject](packets/game-197-SyncIsoObject.md) | SC | R | R / R | – | Test | Used |
| 198 | [ClientCommand](packets/game-198-ClientCommand.md) | SC | R | R / R | R / – | Test | Used |
| 199 | [ObjectModData](packets/game-199-ObjectModData.md) | SC | RO-1 | RO-1 / RO-1 | – | Test | Used |

### IDs 200–249

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 200 | [ObjectChange](packets/game-200-ObjectChange.md) | C | RO-0 | – / RO-0 | – | Source | – |
| 201 | [BloodSplatter](packets/game-201-BloodSplatter.md) | C | R | – / R | – | Test | – |
| 202 | [ZombieDescriptors](packets/game-202-ZombieDescriptors.md) | C | R | – / R | – | Source | – |
| 203 | [StartFire](packets/game-203-StartFire.md) | C | R | – | – | Source | – |
| 204 | [StopFire](packets/game-204-StopFire.md) | SC | R | – | – | Source | – |
| 205 | [UpdateItemSprite](packets/game-205-UpdateItemSprite.md) | SC | R | – / R | – | Test | Used |
| 206 | [SendCustomColor](packets/game-206-SendCustomColor.md) | C | R | – | – | Source | – |
| 207 | [SyncCompost](packets/game-207-SyncCompost.md) | SC | R | – | – | Source | – |
| 208 | [GetModData](packets/game-208-GetModData.md) | S | R | R / – | R / – | Test | Used |
| 209 | [SyncPerks](packets/game-209-SyncPerks.md) | SC | R | R / R | R / – | Test | Used |
| 210 | [SyncEquippedRadioFreq](packets/game-210-SyncEquippedRadioFreq.md) | SC | R | R / R | R / – | Test | Used |
| 211 | [UpdateOverlaySprite](packets/game-211-UpdateOverlaySprite.md) | SC | R | – / R | – | Test | Used |
| 212 | [AddAlarm](packets/game-212-AddAlarm.md) | C | R | – | – | Source | – |
| 213 | [ChangeTextColor](packets/game-213-ChangeTextColor.md) | SC | R | – | – | Source | – |
| 214 | [SyncCustomLightSettings](packets/game-214-SyncCustomLightSettings.md) | SC | R | – / R | – | Test | Used |
| 215 | [ChunkObjectStateResponse](packets/game-215-ChunkObjectStateResponse.md) | C | R | – / R | – | Test | Used |
| 216 | [ChunkObjectStateRequest](packets/game-216-ChunkObjectStateRequest.md) | S | R | R / – | R / – | Test | Used |
| 217 | [StartFishSplash](packets/game-217-StartFishSplash.md) | SC | R | – | – | Source | – |
| 218 | [FishingData](packets/game-218-FishingData.md) | SC | R | R / R | R / R | Test | Used |
| 219 | [ToxicBuilding](packets/game-219-ToxicBuilding.md) | C | R | – | – | Source | – |
| 220 | [AddItemInInventory](packets/game-220-AddItemInInventory.md) | C | R | – / R | – | Source | – |
| 221 | [PlayerInventory](packets/game-221-PlayerInventory.md) | SC | R | – | – | Source | – |
| 222 | [Cheats](packets/game-222-Cheats.md) | SC | RO-0 | RO-0 / RO-0 | – | Source | – |
| 223 | [Teleport](packets/game-223-Teleport.md#blocked-step) | SC | R | – / R | – | Test | Used |
| 224 | [InventoryRequestItem](packets/game-224-InventoryRequestItem.md) | S | R | – | – | Source | – |
| 225 | [InventoryRemoveItem](packets/game-225-InventoryRemoveItem.md) | S | R | – | – | Source | – |
| 226 | [InventoryUpdateItem](packets/game-226-InventoryUpdateItem.md) | S | R | – | – | Source | – |
| 227 | [ChangePlayerStats](packets/game-227-ChangePlayerStats.md) | SC | R | – | – | Source | – |
| 228 | [NetworkUsers](packets/game-228-NetworkUsers.md) | C | R | – | – | Source | – |
| 229 | [PVPEvents](packets/game-229-PVPEvents.md) | SC | R | R / R | – | Source | – |
| 230 | [RequestNetworkUsers](packets/game-230-RequestNetworkUsers.md) | S | R | – | – | Source | – |
| 231 | [NetworkUserAction](packets/game-231-NetworkUserAction.md) | S | R | – | – | Source | – |
| 232 | [BanUnbanUserAction](packets/game-232-BanUnbanUserAction.md) | S | RO-0 | – | – | Source | – |
| 233 | [TeleportUserAction](packets/game-233-TeleportUserAction.md) | S | RO-0 | – | – | Source | – |
| 234 | [TeleportToHimUserAction](packets/game-234-TeleportToHimUserAction.md) | S | RO-0 | – | – | Source | – |
| 235 | [Roles](packets/game-235-Roles.md) | C | R | – | – | Source | – |
| 236 | [RequestRoles](packets/game-236-RequestRoles.md) | S | R | – | – | Source | – |
| 237 | [RolesEdit](packets/game-237-RolesEdit.md) | S | R | – | – | Source | – |
| 238 | [RequestUserLog](packets/game-238-RequestUserLog.md) | SC | R | – | – | Source | – |
| 239 | [AddUserlog](packets/game-239-AddUserlog.md) | S | R | – | – | Source | – |
| 240 | [RemoveUserlog](packets/game-240-RemoveUserlog.md) | S | R | – | – | Source | – |
| 241 | [AddWarningPoint](packets/game-241-AddWarningPoint.md) | S | R | – | – | Source | – |
| 242 | [ConstructedZone](packets/game-242-ConstructedZone.md) | SC | R | – | – | Source | – |
| 243 | [RegisterZone](packets/game-243-RegisterZone.md) | SC | R | – | – | Source | – |
| 244 | [SyncZone](packets/game-244-SyncZone.md) | SC | R | – | – | Source | – |
| 245 | [FactionInvite](packets/game-245-FactionInvite.md) | SC | R | R / R | – | Test | Used |
| 246 | [FactionAccept](packets/game-246-FactionAccept.md) | SC | R | R / R | – | Test | Used |
| 247 | [FactionRemoveMember](packets/game-247-FactionRemoveMember.md) | S | R | – | – | Source | – |
| 248 | [FactionChangeOwner](packets/game-248-FactionChangeOwner.md) | S | R | – | – | Source | – |
| 249 | [FactionChangeTag](packets/game-249-FactionChangeTag.md) | S | R | R / – | – | Test | Used |

### IDs 250–299

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 250 | [FactionChangeTitle](packets/game-250-FactionChangeTitle.md) | SC | R | – | – | Source | – |
| 251 | [FactionDisband](packets/game-251-FactionDisband.md) | SC | R | – | – | Source | – |
| 252 | [FactionCreate](packets/game-252-FactionCreate.md) | S | R | R / – | R / – | Test | Used |
| 253 | [FactionSync](packets/game-253-FactionSync.md) | C | R | – / R | – | Test | Used |
| 254 | [FactionStats](packets/game-254-FactionStats.md) | SC | R | – | – | Source | – |
| 255 | [AddTicket](packets/game-255-AddTicket.md) | S | R | R / – | – | Test | Used |
| 256 | [ViewedTicket](packets/game-256-ViewedTicket.md) | S | R | – | – | Source | – |
| 257 | [ViewTickets](packets/game-257-ViewTickets.md) | SC | R | R / R | – | Test | Used |
| 258 | [RemoveTicket](packets/game-258-RemoveTicket.md) | S | R | – | – | Source | – |
| 259 | [ViewBannedIPs](packets/game-259-ViewBannedIPs.md) | SC | R | – | – | Source | – |
| 260 | [ViewBannedSteamIDs](packets/game-260-ViewBannedSteamIDs.md) | SC | R | – | – | Source | – |
| 261 | [RequestTrading](packets/game-261-RequestTrading.md) | SC | R | – | R / – | Test | Used |
| 262 | [AcceptTrading](packets/game-262-AcceptTrading.md) | SC | R | – | – | Source | – |
| 263 | [RejectTrading](packets/game-263-RejectTrading.md) | SC | R | – | – | Source | – |
| 264 | [TradingUIAddItem](packets/game-264-TradingUIAddItem.md) | SC | RO-0 | – | – | Source | – |
| 265 | [TradingUIRemoveItem](packets/game-265-TradingUIRemoveItem.md) | SC | RO-0 | – | – | Source | – |
| 266 | [TradingUIUpdateState](packets/game-266-TradingUIUpdateState.md) | SC | RO-0 | – | RO-0 / – | Test | Used |
| 267 | [WarStateSync](packets/game-267-WarStateSync.md) | S | R | – | – | Source | – |
| 268 | [WarSync](packets/game-268-WarSync.md) | C | R | – | – | Source | – |
| 269 | [InitPlayerChat](packets/game-269-InitPlayerChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 270 | [PlayerJoinChat](packets/game-270-PlayerJoinChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 271 | [PlayerLeaveChat](packets/game-271-PlayerLeaveChat.md) | C | R | – | – | Source | – |
| 272 | [ChatMessageFromPlayer](packets/game-272-ChatMessageFromPlayer.md) | S | R | R / – | R / – | Test | Used |
| 273 | [ChatMessageToPlayer](packets/game-273-ChatMessageToPlayer.md) | C | R | – / R | – / R | Test | Used |
| 274 | [PlayerStartPMChat](packets/game-274-PlayerStartPMChat.md) | S | R | R / – | – | Test | Used |
| 275 | [AddChatTab](packets/game-275-AddChatTab.md) | C | R | – / R | – / RO-0 | Test | Used |
| 276 | [RemoveChatTab](packets/game-276-RemoveChatTab.md) | C | R | – | – | Source | – |
| 277 | [PlayerConnectedToChat](packets/game-277-PlayerConnectedToChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 278 | [PlayerNotFound](packets/game-278-PlayerNotFound.md) | C | R | – | – | Source | – |
| 279 | [SafehouseInvite](packets/game-279-SafehouseInvite.md) | SC | R | – | – | Source | – |
| 280 | [SafehouseAccept](packets/game-280-SafehouseAccept.md) | SC | R | – | – | Source | – |
| 281 | [SafehouseChangeMember](packets/game-281-SafehouseChangeMember.md) | S | R | – | – | Source | – |
| 282 | [SafehouseChangeOwner](packets/game-282-SafehouseChangeOwner.md) | S | R | – | – | Source | – |
| 283 | [SafehouseChangeRespawn](packets/game-283-SafehouseChangeRespawn.md) | S | R | – | – | Source | – |
| 284 | [SafehouseChangeTitle](packets/game-284-SafehouseChangeTitle.md) | S | R | – | – | Source | – |
| 285 | [SafehouseRelease](packets/game-285-SafehouseRelease.md) | SC | R | – | – | Source | – |
| 286 | [SafehouseClaim](packets/game-286-SafehouseClaim.md) | S | R | – | – | Source | – |
| 287 | [SafezoneClaim](packets/game-287-SafezoneClaim.md) | S | R | R / – | – | Test | – |
| 288 | [SafehouseSync](packets/game-288-SafehouseSync.md) | C | R | – | – | Source | – |
| 289 | [PopmanDebugCommand](packets/game-289-PopmanDebugCommand.md) | SC | U | – | – | Source | – |
| 290 | [ServerDebugInfo](packets/game-290-ServerDebugInfo.md) | SC | U | – | – | Source | – |
| 291 | [ServerLOS](packets/game-291-ServerLOS.md) | SC | U | – | – | Source | – |
| 292 | [WaveSignal](packets/game-292-WaveSignal.md) | SC | R | – / R | – | Test | Used |
| 293 | [PlayerListensChannel](packets/game-293-PlayerListensChannel.md) | S | R | R / – | – | Test | Used |
| 294 | [RadioServerData](packets/game-294-RadioServerData.md) | SC | R | R / R | R / R | Test | Used |
| 295 | [RadioDeviceDataState](packets/game-295-RadioDeviceDataState.md) | SC | R | – / R | – | Test | Used |
| 296 | [RadioPostSilenceEvent](packets/game-296-RadioPostSilenceEvent.md) | C | R | – | – | Source | – |
| 297 | [SyncRadioData](packets/game-297-SyncRadioData.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 298 | [BodyPartSync](packets/game-298-BodyPartSync.md) | C | R | – / R | – | Source | – |
| 299 | [DebugStory](packets/game-299-DebugStory.md) | S | R | – | – | Source | – |

### IDs 300–305

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 300 | [SendItemListNet](packets/game-300-SendItemListNet.md) | SC | R | – | – | Source | – |
| 301 | [GameEntity](packets/game-301-GameEntity.md) | SC | RO-0 | – / RO-0 | – | Source | – |
| 302 | [SyncEntityResource](packets/game-302-SyncEntityResource.md) | C | RO-0 | – | – | Source | – |
| 303 | [ExtraInfo](packets/game-303-ExtraInfo.md) | C | RO-0 | – | – | Source | – |
| 304 | [PlayerRole](packets/game-304-PlayerRole.md) | C | RO-0 | – / RO-0 | – / RO-0 | Test | Used |
| 305 | [DebugRemoveItem](packets/game-305-DebugRemoveItem.md) | S | RO-1 | RO-1 / – | – | Source | – |
