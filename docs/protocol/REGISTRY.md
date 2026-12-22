# Game packet registry audit

This audit compares [Build 42.23.0](VERSION.md), the [two-player captures](packets/README.md#two-player-observations),
the [tested ID list](coverage.toml) and the [running server](../SERVER.md).
It covers game messages inside RakNet. The transport has a [separate reference](packets/README.md#raknet-messages).

| Evidence | Game IDs | Interpretation |
| --- | ---: | --- |
| Registry | 306 | Ordinals 0 through 305. All linked packet settings and inline handlers resolved. |
| Documented with a dedicated page | 143 | 142 IDs in M/N/L/R/S plus the earlier refusal 102. |
| With at least one tested captured form | 102 | All 102 names agree with the registry. A test may cover a single direction or subtype. |
| Documented without a tested form | 41 | These pages record evidence and the open questions. |
| Registry only | 163 | **UNVERIFIED** on the wire. No field layout inferred from the name. |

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

**Test** identifies a fixture-backed codec. **Page** identifies a documented
observation. **Index** means only the registry entry is known here. **Used**
marks a selected live receive or send path, including validation and intentionally
empty replies. It says nothing about simulation completeness. For instance, 209
is checked without granting client-supplied levels. A server may also send data
outside the five recordings after a subsequent implementation change.

## Mismatches and omissions

* **Dispatch.** `GameClient` routes terrain data directly to `WorldStreamer`
  before ordinary handling. IDs 40 and 42 arrive at the client even though their
  generic handler masks omit it. ID 44 also needs a direct dispatch check.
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
  updates (24, S1916 and S1960). There is no authoritative health stream yet.
  Decline 37 and the treatment path are **UNVERIFIED**. The server checks
  horizontal distance on each axis and vertical separation before consent.
  IDs 8 and 9 still need secondary slots and denial examples. Safety 23
  needs server-owned cooldowns and revocation.
* **Presentation and time.** 55 selects a zombie target. Ownership transfers
  and corpse simulation need additional state. For 177 the extra byte after
  zero flags in 15 records remains **UNVERIFIED**. 297 supports an empty or validated nearby
  route. Multiple devices require authoritative equipment. The periodic
  clock and dry puddles (106, 192) run every ten active seconds. A separate
  ten-game-minute timer refreshes 191. Active weather remains **UNVERIFIED**.
* **Chat.** Say S1482–1484, General S1616–1618 and Shout S2803–2808,
  S2817–2819 confirm delivery to the other client. N5504 and N5506 also
  show tab activation during private chat. A reconnect retires the server
  membership. Client cleanup via 271 or 278 remains **UNVERIFIED**.
* **Inventory.** S608 and S2575 requested garment removal. Cancellations
  followed at S816 and S2676. A transfer could not begin without the timed
  action reply. The stock floor sequence M2330–2339 is 120, 120, 126, 129,
  120. It creates a world object. Sending 125 to a floor destination would
  misrepresent the exchange. See [server limits](../SERVER.md#inventory-and-items-on-the-floor).
  Partial clothing updates, the last worn item, secondary hand and visual-only
  equipment (17–19), contested transfers, rejection and extra transfer options
  (120), repeated item groups (125/126) and item-specific data (149) still
  need focused fixtures or an authoritative item model.
* **Progression.** The observer form of 209 is distinct from the report,
  as verified in M3154 and M7443. Player statistics, health, effects and XP
  (167–172) require an authoritative model. A refresh of 170 after 7 or 15
  cannot use invented values.

## Recommended implementation order

1. **Finish the inventory loop.** Verify unequip and drop again in a stock
   client, then capture wearing, pickup, a failed move and a concurrent pickup.
   Bind 125, 126, 129 and 132 to the same transaction. Verify unload and
   revisit behavior before adding persistent container changes. Trade 261
   and 266 alone cannot authorize an exchange. IDs 262–265 remain **UNVERIFIED**.
2. **Use existing confirmed forms.** Add stationary player refresh and fuller
   responses to 15 as authoritative state becomes available. Faction create,
   invite, accept, tag and sync (252, 245, 246, 249, 253) already have fixtures.
   S3389 received no 253 or faction chat join. Implement ownership, uniqueness,
   persistence and channel permissions together. These are independent of
   terrain generation.
3. **Build state before exposing effects.** Implement health and progression
   before granting examination, skill or damage effects. Apply map privacy to
   118. Establish per-square object identities, changes and chunk revisions
   before serving changed terrain, region state and object mutations
   (39–42, 194, 215–216). The observed zero-CRC path proves only fresh terrain.

## All registry entries

### IDs 0–49

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 0 | [Checksum](packets/game-000-Checksum.md) | SCL | RO-0 | RO-0 / RO-0 | – | Page | – |
| 1 | [Login](packets/game-001-Login.md) | S | RO-0 | RO-0 / – | RO-0 / – | Test | Used |
| 2 | [LoginQueueRequest](packets/game-002-LoginQueueRequest.md) | SL | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 3 | [LoginQueueDone](packets/game-003-LoginQueueDone.md) | SL | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 4 | [LoadPlayerProfile](packets/game-004-LoadPlayerProfile.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 5 | [CreatePlayer](packets/game-005-CreatePlayer.md) | SCL | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 6 | [PlayerConnect](packets/game-006-PlayerConnect.md) | S | RO-0 | RO-0 / – | RO-0 / – | Test | Used |
| 7 | [ConnectedPlayer](packets/game-007-ConnectedPlayer.md) | C | RO-0 | – / RO-0 | – / RO-0 | Test | Used |
| 8 | [ConnectCoop](packets/game-008-ConnectCoop.md) | S | R | R / – | – | Test | – |
| 9 | [ConnectedCoop](packets/game-009-ConnectedCoop.md) | C | R | – / R | – | Test | – |
| 10 | GoogleAuthKey | SCL | R | – | – | Index | – |
| 11 | GoogleAuth | S | R | – | – | Index | – |
| 12 | GoogleAuthRequest | L | R | – | – | Index | – |
| 13 | [PlayerUpdateReliable](packets/game-013-PlayerUpdateReliable.md) | SC | RO-5 | RO-5 / RO-5 | RO-5 / RO-5 | Test | Used |
| 14 | PlayerUpdateUnreliable | SC | US-5 | – | – | Index | – |
| 15 | [PlayerDataRequest](packets/game-015-PlayerDataRequest.md) | S | R | R / – | – | Test | Used |
| 16 | [HumanVisual](packets/game-016-HumanVisual.md) | SC | R | R / R | – | Test | – |
| 17 | [SyncClothing](packets/game-017-SyncClothing.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | Used |
| 18 | [SyncVisuals](packets/game-018-SyncVisuals.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | – |
| 19 | [Equip](packets/game-019-Equip.md) | SC | RO-0 | RO-0 / RO-0 | – | Test | – |
| 20 | AddXPMultiplier | C | R | – | – | Index | – |
| 21 | [HaloText](packets/game-021-HaloText.md) | C | R | – / R | – | Test | – |
| 22 | [PlayerDeath](packets/game-022-PlayerDeath.md) | C | RO-0 | – / RO-0 | – | Page | – |
| 23 | [ChangeSafety](packets/game-023-ChangeSafety.md) | SC | R | R / R | – | Test | – |
| 24 | [BodyDamageUpdate](packets/game-024-BodyDamageUpdate.md) | SC | R | R / R | R / – | Test | – |
| 25 | GameCharacterAttachedItem | SC | R | – | – | Index | – |
| 26 | VariableSync | SCL | RO-0 | – | – | Index | – |
| 27 | [SyncPlayerStats](packets/game-027-SyncPlayerStats.md) | SC | R | – / R | – | Test | – |
| 28 | [SyncPlayerFields](packets/game-028-SyncPlayerFields.md) | C | R | – / R | – | Test | – |
| 29 | ForageItemFound | S | R | – | – | Index | – |
| 30 | ForageRequestZone | S | R | – | – | Index | – |
| 31 | ForagePool | C | R | – | – | Index | – |
| 32 | ForageSpot | S | R | – | – | Index | – |
| 33 | PlayerDropHeldItems | S | RO-1 | – | – | Index | – |
| 34 | ClothingWetness | C | R | – | – | Index | – |
| 35 | [RequestMedicalCheck](packets/game-035-RequestMedicalCheck.md) | SC | R | R / R | R / R | Test | Used |
| 36 | [AcceptMedicalCheck](packets/game-036-AcceptMedicalCheck.md) | SC | R | R / R | R / R | Test | Used |
| 37 | RejectMedicalCheck | S | R | – | – | Index | – |
| 38 | HiddenAuthors | SC | RO-0 | – | – | Index | – |
| 39 | [ServerMap](packets/game-039-ServerMap.md) | CL | RO-4 | – / RO-4 | – | Test | – |
| 40 | [SentChunk](packets/game-040-SentChunk.md) | – | R | – / R | – | Page | – |
| 41 | [RequestZipList](packets/game-041-RequestZipList.md) | S | R | R / – | R / – | Test | Used |
| 42 | [NotRequiredInZip](packets/game-042-NotRequiredInZip.md) | S | R | – | – / R | Test | Used |
| 43 | [RequestData](packets/game-043-RequestData.md) | SCL | R | R / R | R / R | Test | Used |
| 44 | ChunkNotReady | – | R | – | – | Index | – |
| 45 | [ZombieList](packets/game-045-ZombieList.md) | C | U | – / U | – | Test | – |
| 46 | [ZombieSimulationUnreliable](packets/game-046-ZombieSimulationUnreliable.md) | S | U | R, U / – | – | Page | – |
| 47 | [ZombieSimulationReliable](packets/game-047-ZombieSimulationReliable.md) | S | R | R / – | – | Page | – |
| 48 | [ZombieSynchronizationUnreliable](packets/game-048-ZombieSynchronizationUnreliable.md) | C | U | – / R, U | – | Page | – |
| 49 | [ZombieSynchronizationReliable](packets/game-049-ZombieSynchronizationReliable.md) | C | R | – / R | – | Page | – |

### IDs 50–99

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 50 | ZombieDeleteOnClient | C | R | – | – | Index | – |
| 51 | [ZombieRequest](packets/game-051-ZombieRequest.md) | S | R | R / – | – | Test | – |
| 52 | [ZombieStagger](packets/game-052-ZombieStagger.md) | SC | RO-0 | RO-0 / RO-0 | – | Page | – |
| 53 | [ZombieDeath](packets/game-053-ZombieDeath.md) | C | RO-0 | – / RO-0 | – | Page | – |
| 54 | SlowFactor | C | R | – | – | Index | – |
| 55 | [ZombieControl](packets/game-055-ZombieControl.md) | C | R | – / R | – | Test | – |
| 56 | [Thump](packets/game-056-Thump.md) | SC | R | R / R | – | Page | – |
| 57 | [ZombieFall](packets/game-057-ZombieFall.md) | SC | RO-0 | RO-0 / – | – | Test | – |
| 58 | AnimalCommand | SC | RO-1 | – | – | Index | – |
| 59 | AnimalOwnership | C | RO-7 | – | – | Index | – |
| 60 | AnimalPacket | SC | U | – | – | Index | – |
| 61 | [AnimalUpdateReliable](packets/game-061-AnimalUpdateReliable.md) | SC | R | R / R | – | Page | – |
| 62 | [AnimalUpdateUnreliable](packets/game-062-AnimalUpdateUnreliable.md) | SC | U | – / R, U | – | Page | – |
| 63 | AnimalEvent | SC | R | – | – | Index | – |
| 64 | AnimalDeath | C | RO-0 | – | – | Index | – |
| 65 | AnimalTracks | SC | R | – | – | Index | – |
| 66 | AddTrack | C | R | – | – | Index | – |
| 67 | [ManageAnimalTrackOnWorldMap](packets/game-067-ManageAnimalTrackOnWorldMap.md) | C | R | – / R | – | Page | – |
| 68 | [VehicleRequest](packets/game-068-VehicleRequest.md) | S | R | R / – | – | Test | – |
| 69 | [VehicleFullUpdate](packets/game-069-VehicleFullUpdate.md) | C | RO-0 | – / RO-0 | – | Page | – |
| 70 | [VehicleUpdate](packets/game-070-VehicleUpdate.md) | C | RO-0 | – / RO-0 | – | Page | – |
| 71 | VehiclePhysicsReliable | SC | R | – | – | Index | – |
| 72 | VehiclePhysicsUnreliable | SC | U | – | – | Index | – |
| 73 | VehicleTowingAttach | C | RO-0 | – | – | Index | – |
| 74 | VehicleTowingDetach | C | RO-0 | – | – | Index | – |
| 75 | [VehicleTowingState](packets/game-075-VehicleTowingState.md) | C | R | – / R | – | Test | – |
| 76 | [VehicleRemove](packets/game-076-VehicleRemove.md) | C | RO-0 | – / RO-0 | – | Test | – |
| 77 | VehicleCollide | S | R | – | – | Index | – |
| 78 | VehiclePassengerPosition | SC | R | – | – | Index | – |
| 79 | VehiclePassengerRequest | S | R | – | – | Index | – |
| 80 | VehiclePassengerResponse | C | R | – | – | Index | – |
| 81 | VehicleEnter | SC | RO-0 | – | – | Index | – |
| 82 | VehicleExit | SC | RO-0 | – | – | Index | – |
| 83 | VehicleSwitchSeat | SC | RO-0 | – | – | Index | – |
| 84 | VehicleSoundAddVehicle | CL | R | – | – | Index | – |
| 85 | VehicleSoundRemoveVehicle | CL | R | – | – | Index | – |
| 86 | VehicleSoundUpdateVehicle | CL | R | – | – | Index | – |
| 87 | [State](packets/game-087-State.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 88 | Helicopter | C | R | – | – | Index | – |
| 89 | [SmashWindow](packets/game-089-SmashWindow.md) | SC | R | R / R | – | Test | – |
| 90 | [EatFood](packets/game-090-EatFood.md) | SC | R | – / R | – | Page | – |
| 91 | Drink | S | R | – | – | Index | – |
| 92 | BurnCorpse | S | R | – | – | Index | – |
| 93 | SneezeCough | C | U | – | – | Index | – |
| 94 | [AddBlood](packets/game-094-AddBlood.md) | C | R | – / R | – | Test | – |
| 95 | RemoveBlood | SC | R | – | – | Index | – |
| 96 | WakeUpPlayer | SC | R | – | – | Index | – |
| 97 | [EatBody](packets/game-097-EatBody.md) | SC | R | R / R | – | Page | – |
| 98 | ReadAnnotedMap | S | R | – | – | Index | – |
| 99 | ZombieHelmetFalling | C | R | – | – | Index | – |

### IDs 100–149

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 100 | [TimeSync](packets/game-100-TimeSync.md) | SCL | R | R / R | R / R | Test | Used |
| 101 | SetMultiplier | C | R | – | – | Index | – |
| 102 | [AccessDenied](packets/game-102-AccessDenied.md) | L | R | – | – | Test | Used |
| 103 | StartPause | C | RO-0 | – | – | Index | – |
| 104 | StopPause | C | RO-0 | – | – | Index | – |
| 105 | [PlayerTimeout](packets/game-105-PlayerTimeout.md) | CL | R | – / R | – / R | Test | Used |
| 106 | [SyncClock](packets/game-106-SyncClock.md) | CL | R | – / R | – / R | Test | Used |
| 107 | [SandboxOptions](packets/game-107-SandboxOptions.md) | SC | R | R / R | – | Page | – |
| 108 | ServerQuit | C | R | – | – | Index | – |
| 109 | [MessageForAdmin](packets/game-109-MessageForAdmin.md) | C | R | – / R | – | Test | – |
| 110 | [MetaData](packets/game-110-MetaData.md) | CL | R | – / R | – | Test | – |
| 111 | MetaGrid | C | R | – | – | Index | – |
| 112 | WorldMessage | S | R | – | – | Index | – |
| 113 | [ReceiveCommand](packets/game-113-ReceiveCommand.md) | S | RO-0 | RO-0 / – | – | Test | – |
| 114 | [ReloadOptions](packets/game-114-ReloadOptions.md) | C | R | – / R | – | Page | – |
| 115 | Kicked | CL | R | – | – | Index | – |
| 116 | Ping | SCL | U | – | – | Index | – |
| 117 | [SpawnRegion](packets/game-117-SpawnRegion.md) | CL | R | – / R | – / R | Test | Used |
| 118 | [WorldMapPlayerPosition](packets/game-118-WorldMapPlayerPosition.md) | SC | US-0 | US-0 / US-0 | – | Test | – |
| 119 | WorldMap | SCL | R | – | – | Index | – |
| 120 | [ItemTransaction](packets/game-120-ItemTransaction.md) | SC | RO-1 | RO-1 / RO-1 | – | Test | Used |
| 121 | [GeneralAction](packets/game-121-GeneralAction.md) | S | RO-1 | RO-1 / – | RO-1 / – | Test | Used |
| 122 | [NetTimedAction](packets/game-122-NetTimedAction.md) | SC | RO-1 | RO-1 / RO-1 | RO-1 / – | Test | Used |
| 123 | BuildAction | SC | RO-1 | – | – | Index | – |
| 124 | FishingAction | SC | RO-1 | – | – | Index | – |
| 125 | [AddInventoryItemToContainer](packets/game-125-AddInventoryItemToContainer.md) | C | RO-1 | – / RO-1 | – | Test | – |
| 126 | [RemoveInventoryItemFromContainer](packets/game-126-RemoveInventoryItemFromContainer.md) | SC | RO-1 | – / RO-1 | – | Test | Used |
| 127 | ReplaceInventoryItemInContainer | C | RO-1 | – | – | Index | – |
| 128 | SyncItemDelete | C | RO-1 | – | – | Index | – |
| 129 | [AddItemToMap](packets/game-129-AddItemToMap.md) | C | RO-1 | – / RO-1 | – | Test | Used |
| 130 | AddObjectToMap | SC | RO-1 | – | – | Index | – |
| 131 | AddCorpseToMap | C | RO-0 | – | – | Index | – |
| 132 | [RemoveItemFromSquare](packets/game-132-RemoveItemFromSquare.md) | C | RO-1 | – / RO-1 | – | Test | – |
| 133 | RemoveCorpseFromMap | SC | R | – | – | Index | – |
| 134 | [RequestItemsForContainer](packets/game-134-RequestItemsForContainer.md) | S | R | R / – | – | Page | – |
| 135 | RemoveContestedItemsFromInventory | C | R | – | – | Index | – |
| 136 | [ItemStats](packets/game-136-ItemStats.md) | SC | RO-0 | – / RO-0 | – | Page | – |
| 137 | [AddBrokenGlass](packets/game-137-AddBrokenGlass.md) | SC | R | R / R | – | Test | – |
| 138 | AddExplosiveTrap | C | R | – | – | Index | – |
| 139 | SledgehammerDestroy | SC | R | – | – | Index | – |
| 140 | SyncPlayerAlarmClock | SC | R | – | – | Index | – |
| 141 | SyncWorldAlarmClock | SC | R | – | – | Index | – |
| 142 | SyncExtendedPlacement | SC | R | – | – | Index | – |
| 143 | SyncItemActivated | SC | RO-1 | – | – | Index | – |
| 144 | [GlobalObjects](packets/game-144-GlobalObjects.md) | SC | R | R / RO-0 | – | Page | – |
| 145 | ReceiveModData | SC | R | – | – | Index | – |
| 146 | ReceiveContainerModData | SC | R | – | – | Index | – |
| 147 | GlobalModData | SC | R | – | – | Index | – |
| 148 | GlobalModDataRequest | S | R | – | – | Index | – |
| 149 | [SyncItemFields](packets/game-149-SyncItemFields.md) | SC | R | R / R | – | Test | – |

### IDs 150–199

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 150 | SyncItemModData | C | R | – | – | Index | – |
| 151 | SyncHandWeaponFields | C | R | – | – | Index | – |
| 152 | [PlayerHit](packets/game-152-PlayerHit.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / – | Page | – |
| 153 | PlayerHitSquare | – | RO-0 | – | – | Index | – |
| 154 | PlayerHitObject | – | RO-0 | – | – | Index | – |
| 155 | PlayerHitVehicle | – | RO-0 | – | – | Index | – |
| 156 | PlayerHitZombie | – | RO-0 | – | – | Index | – |
| 157 | PlayerHitPlayer | – | RO-0 | – | – | Index | – |
| 158 | PlayerHitAnimal | – | RO-0 | – | – | Index | – |
| 159 | [ZombieHitPlayer](packets/game-159-ZombieHitPlayer.md) | SC | RO-0 | RO-0 / – | – | Page | – |
| 160 | AnimalHitPlayer | C | RO-0 | – | – | Index | – |
| 161 | AnimalHitAnimal | C | RO-0 | – | – | Index | – |
| 162 | AnimalHitThumpable | C | RO-0 | – | – | Index | – |
| 163 | [ZombieHitThumpable](packets/game-163-ZombieHitThumpable.md) | SC | RO-0 | RO-0 / RO-0 | – | Page | – |
| 164 | VehicleHitZombie | SC | RO-0 | – | – | Index | – |
| 165 | VehicleHitPlayer | SC | RO-0 | – | – | Index | – |
| 166 | VehicleHitAnimal | S | RO-0 | – | – | Index | – |
| 167 | [PlayerDamage](packets/game-167-PlayerDamage.md) | C | RO-10 | – / RO-10 | – | Test | – |
| 168 | [PlayerStats](packets/game-168-PlayerStats.md) | C | RO-12 | – / RO-12 | – | Test | – |
| 169 | [PlayerHealth](packets/game-169-PlayerHealth.md) | C | RO-14 | – / RO-14 | – | Test | – |
| 170 | [PlayerInjuries](packets/game-170-PlayerInjuries.md) | C | RO-9 | – / RO-9 | – | Test | – |
| 171 | [PlayerEffects](packets/game-171-PlayerEffects.md) | C | RO-13 | – / RO-13 | – | Test | – |
| 172 | [PlayerXp](packets/game-172-PlayerXp.md) | SC | RO-11 | – / RO-11 | – | Test | – |
| 173 | [AttackCollisionCheckPacket](packets/game-173-AttackCollisionCheckPacket.md) | S | RO-0 | RO-0 / – | RO-0 / – | Page | – |
| 174 | PlayerEmptyShot | SC | U | – | – | Index | – |
| 175 | PlayerSteppedOnGlass | S | R | – | – | Index | – |
| 176 | HitStatistic | C | R | – | – | Index | – |
| 177 | [PlaySound](packets/game-177-PlaySound.md) | SC | R | R / R | R / R | Test | Used |
| 178 | RangedWeaponSound | SC | R | – | – | Index | – |
| 179 | LoopedRangedWeaponSound | SC | R | – | – | Index | – |
| 180 | [WorldSoundPacket](packets/game-180-WorldSoundPacket.md) | SC | R | R / R | R / – | Test | – |
| 181 | AddAmbient | C | R | – | – | Index | – |
| 182 | ZombieSound | C | R | – | – | Index | – |
| 183 | [PlayWorldSound](packets/game-183-PlayWorldSound.md) | SC | R | R / R | – | Test | – |
| 184 | [StopSound](packets/game-184-StopSound.md) | SC | R | R / R | R / R | Test | Used |
| 185 | PlaySoundEveryPlayer | C | R | – | – | Index | – |
| 186 | [Statistics](packets/game-186-Statistics.md) | SC | US-0 | US-0 / RS-0 | – | Page | – |
| 187 | [ScoreboardUpdate](packets/game-187-ScoreboardUpdate.md) | SC | R | R / R | R / R | Test | Used |
| 188 | [Weather](packets/game-188-Weather.md) | C | R | – / R | – | Page | – |
| 189 | StartRain | C | R | – | – | Index | – |
| 190 | StopRain | C | R | – | – | Index | – |
| 191 | [ClimateManagerPacket](packets/game-191-ClimateManagerPacket.md) | SC | R | – / R | – / R | Test | Used |
| 192 | [SyncPuddles](packets/game-192-SyncPuddles.md) | C | R | – / R | – / R | Test | Used |
| 193 | [IsoRegionServerPacket](packets/game-193-IsoRegionServerPacket.md) | C | R | – / R | – | Page | – |
| 194 | [IsoRegionClientRequestFullUpdate](packets/game-194-IsoRegionClientRequestFullUpdate.md) | S | R | R / – | R / – | Test | Used |
| 195 | [SyncNonPvpZone](packets/game-195-SyncNonPvpZone.md) | SC | R | R / R | – | Test | – |
| 196 | SyncThumpable | SC | R | – | – | Index | – |
| 197 | [SyncIsoObject](packets/game-197-SyncIsoObject.md) | SC | R | R / R | – | Page | – |
| 198 | [ClientCommand](packets/game-198-ClientCommand.md) | SC | R | R / R | R / – | Page | – |
| 199 | [ObjectModData](packets/game-199-ObjectModData.md) | SC | RO-1 | RO-1 / RO-1 | – | Page | – |

### IDs 200–249

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 200 | [ObjectChange](packets/game-200-ObjectChange.md) | C | RO-0 | – / RO-0 | – | Page | – |
| 201 | [BloodSplatter](packets/game-201-BloodSplatter.md) | C | R | – / R | – | Test | – |
| 202 | [ZombieDescriptors](packets/game-202-ZombieDescriptors.md) | C | R | – / R | – | Page | – |
| 203 | StartFire | C | R | – | – | Index | – |
| 204 | StopFire | SC | R | – | – | Index | – |
| 205 | [UpdateItemSprite](packets/game-205-UpdateItemSprite.md) | SC | R | – / R | – | Test | – |
| 206 | SendCustomColor | C | R | – | – | Index | – |
| 207 | SyncCompost | SC | R | – | – | Index | – |
| 208 | [GetModData](packets/game-208-GetModData.md) | S | R | R / – | R / – | Test | Used |
| 209 | [SyncPerks](packets/game-209-SyncPerks.md) | SC | R | R / R | R / – | Test | Used |
| 210 | [SyncEquippedRadioFreq](packets/game-210-SyncEquippedRadioFreq.md) | SC | R | R / R | R / – | Test | Used |
| 211 | [UpdateOverlaySprite](packets/game-211-UpdateOverlaySprite.md) | SC | R | – / R | – | Test | – |
| 212 | AddAlarm | C | R | – | – | Index | – |
| 213 | ChangeTextColor | SC | R | – | – | Index | – |
| 214 | [SyncCustomLightSettings](packets/game-214-SyncCustomLightSettings.md) | SC | R | – / R | – | Test | – |
| 215 | [ChunkObjectStateResponse](packets/game-215-ChunkObjectStateResponse.md) | C | R | – / R | – | Page | – |
| 216 | [ChunkObjectStateRequest](packets/game-216-ChunkObjectStateRequest.md) | S | R | R / – | R / – | Test | Used |
| 217 | StartFishSplash | SC | R | – | – | Index | – |
| 218 | [FishingData](packets/game-218-FishingData.md) | SC | R | R / R | R / R | Test | Used |
| 219 | ToxicBuilding | C | R | – | – | Index | – |
| 220 | [AddItemInInventory](packets/game-220-AddItemInInventory.md) | C | R | – / R | – | Page | – |
| 221 | PlayerInventory | SC | R | – | – | Index | – |
| 222 | [Cheats](packets/game-222-Cheats.md) | SC | RO-0 | RO-0 / RO-0 | – | Page | – |
| 223 | [Teleport](packets/game-223-Teleport.md) | SC | R | – / R | – | Test | – |
| 224 | InventoryRequestItem | S | R | – | – | Index | – |
| 225 | InventoryRemoveItem | S | R | – | – | Index | – |
| 226 | InventoryUpdateItem | S | R | – | – | Index | – |
| 227 | ChangePlayerStats | SC | R | – | – | Index | – |
| 228 | NetworkUsers | C | R | – | – | Index | – |
| 229 | [PVPEvents](packets/game-229-PVPEvents.md) | SC | R | R / R | – | Page | – |
| 230 | RequestNetworkUsers | S | R | – | – | Index | – |
| 231 | NetworkUserAction | S | R | – | – | Index | – |
| 232 | BanUnbanUserAction | S | RO-0 | – | – | Index | – |
| 233 | TeleportUserAction | S | RO-0 | – | – | Index | – |
| 234 | TeleportToHimUserAction | S | RO-0 | – | – | Index | – |
| 235 | Roles | C | R | – | – | Index | – |
| 236 | RequestRoles | S | R | – | – | Index | – |
| 237 | RolesEdit | S | R | – | – | Index | – |
| 238 | RequestUserLog | SC | R | – | – | Index | – |
| 239 | AddUserlog | S | R | – | – | Index | – |
| 240 | RemoveUserlog | S | R | – | – | Index | – |
| 241 | AddWarningPoint | S | R | – | – | Index | – |
| 242 | ConstructedZone | SC | R | – | – | Index | – |
| 243 | RegisterZone | SC | R | – | – | Index | – |
| 244 | SyncZone | SC | R | – | – | Index | – |
| 245 | [FactionInvite](packets/game-245-FactionInvite.md) | SC | R | R / R | – | Test | – |
| 246 | [FactionAccept](packets/game-246-FactionAccept.md) | SC | R | R / R | – | Test | – |
| 247 | FactionRemoveMember | S | R | – | – | Index | – |
| 248 | FactionChangeOwner | S | R | – | – | Index | – |
| 249 | [FactionChangeTag](packets/game-249-FactionChangeTag.md) | S | R | R / – | – | Test | – |

### IDs 250–299

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 250 | FactionChangeTitle | SC | R | – | – | Index | – |
| 251 | FactionDisband | SC | R | – | – | Index | – |
| 252 | [FactionCreate](packets/game-252-FactionCreate.md) | S | R | R / – | R / – | Test | – |
| 253 | [FactionSync](packets/game-253-FactionSync.md) | C | R | – / R | – | Test | – |
| 254 | FactionStats | SC | R | – | – | Index | – |
| 255 | [AddTicket](packets/game-255-AddTicket.md) | S | R | R / – | – | Test | Used |
| 256 | ViewedTicket | S | R | – | – | Index | – |
| 257 | [ViewTickets](packets/game-257-ViewTickets.md) | SC | R | R / R | – | Test | Used |
| 258 | RemoveTicket | S | R | – | – | Index | – |
| 259 | ViewBannedIPs | SC | R | – | – | Index | – |
| 260 | ViewBannedSteamIDs | SC | R | – | – | Index | – |
| 261 | [RequestTrading](packets/game-261-RequestTrading.md) | SC | R | – | R / – | Test | – |
| 262 | AcceptTrading | SC | R | – | – | Index | – |
| 263 | RejectTrading | SC | R | – | – | Index | – |
| 264 | TradingUIAddItem | SC | RO-0 | – | – | Index | – |
| 265 | TradingUIRemoveItem | SC | RO-0 | – | – | Index | – |
| 266 | [TradingUIUpdateState](packets/game-266-TradingUIUpdateState.md) | SC | RO-0 | – | RO-0 / – | Test | – |
| 267 | WarStateSync | S | R | – | – | Index | – |
| 268 | WarSync | C | R | – | – | Index | – |
| 269 | [InitPlayerChat](packets/game-269-InitPlayerChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 270 | [PlayerJoinChat](packets/game-270-PlayerJoinChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 271 | PlayerLeaveChat | C | R | – | – | Index | – |
| 272 | [ChatMessageFromPlayer](packets/game-272-ChatMessageFromPlayer.md) | S | R | R / – | R / – | Test | Used |
| 273 | [ChatMessageToPlayer](packets/game-273-ChatMessageToPlayer.md) | C | R | – / R | – / R | Test | Used |
| 274 | [PlayerStartPMChat](packets/game-274-PlayerStartPMChat.md) | S | R | R / – | – | Test | Used |
| 275 | [AddChatTab](packets/game-275-AddChatTab.md) | C | R | – / R | – / RO-0 | Test | Used |
| 276 | RemoveChatTab | C | R | – | – | Index | – |
| 277 | [PlayerConnectedToChat](packets/game-277-PlayerConnectedToChat.md) | C | R | – / R | – / RO-0 | Test | Used |
| 278 | PlayerNotFound | C | R | – | – | Index | – |
| 279 | SafehouseInvite | SC | R | – | – | Index | – |
| 280 | SafehouseAccept | SC | R | – | – | Index | – |
| 281 | SafehouseChangeMember | S | R | – | – | Index | – |
| 282 | SafehouseChangeOwner | S | R | – | – | Index | – |
| 283 | SafehouseChangeRespawn | S | R | – | – | Index | – |
| 284 | SafehouseChangeTitle | S | R | – | – | Index | – |
| 285 | SafehouseRelease | SC | R | – | – | Index | – |
| 286 | SafehouseClaim | S | R | – | – | Index | – |
| 287 | [SafezoneClaim](packets/game-287-SafezoneClaim.md) | S | R | R / – | – | Test | – |
| 288 | SafehouseSync | C | R | – | – | Index | – |
| 289 | PopmanDebugCommand | SC | U | – | – | Index | – |
| 290 | ServerDebugInfo | SC | U | – | – | Index | – |
| 291 | ServerLOS | SC | U | – | – | Index | – |
| 292 | [WaveSignal](packets/game-292-WaveSignal.md) | SC | R | – / R | – | Test | – |
| 293 | [PlayerListensChannel](packets/game-293-PlayerListensChannel.md) | S | R | R / – | – | Test | – |
| 294 | [RadioServerData](packets/game-294-RadioServerData.md) | SC | R | R / R | R / R | Test | Used |
| 295 | [RadioDeviceDataState](packets/game-295-RadioDeviceDataState.md) | SC | R | – / R | – | Test | – |
| 296 | RadioPostSilenceEvent | C | R | – | – | Index | – |
| 297 | [SyncRadioData](packets/game-297-SyncRadioData.md) | SC | RO-0 | RO-0 / RO-0 | RO-0 / RO-0 | Test | Used |
| 298 | [BodyPartSync](packets/game-298-BodyPartSync.md) | C | R | – / R | – | Page | – |
| 299 | DebugStory | S | R | – | – | Index | – |

### IDs 300–305

| ID | Name | Paths | Default | M/N | L/R/S | Evidence | Server |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 300 | SendItemListNet | SC | R | – | – | Index | – |
| 301 | [GameEntity](packets/game-301-GameEntity.md) | SC | RO-0 | – / RO-0 | – | Page | – |
| 302 | SyncEntityResource | C | RO-0 | – | – | Index | – |
| 303 | ExtraInfo | C | RO-0 | – | – | Index | – |
| 304 | [PlayerRole](packets/game-304-PlayerRole.md) | C | RO-0 | – / RO-0 | – / RO-0 | Test | Used |
| 305 | [DebugRemoveItem](packets/game-305-DebugRemoveItem.md) | S | RO-1 | RO-1 / – | – | Page | – |
