# Packet reference

[Build 42.23.0](../VERSION.md) · [Capture guide](../CAPTURE.md) · [Fixture sources](../../../crates/protocol/tests/fixtures/README.md)

Each page covers one ID across its observed directions and variants.
The [observation index](#two-player-observations) preserves the historical runs.
The [additional layouts](#additional-source-layouts) cover the rest of the registry.
A passing variant alone does not establish a playable session.

The [runtime direction checks](../REGISTRY.md#runtime-routing) cover all
306 ordinals. Direction, structural validation and gameplay ownership
are separate. The registry tracks captured examples independently.

[Game packets](#game-packets) · [Additional source layouts](#additional-source-layouts) · [RakNet messages](#raknet-messages) · [Framing](#framing) · [Evidence](#evidence-and-units)

## Yard session V

V identifies the local 2026-12-24 Build 42.23.0 no-Steam client on
Ruzoid. Frame numbers are local to the loopback recording. Client requests
provide evidence for those directions. Ruzoid replies do not establish
official server behavior. The capture began after world entry.

W is the follow-up with the same unmodified client and a fresh cache.
W182 contains two stationary queries before publication. W189 is the
complete initial grid. The client displayed a fedora and long skirt on
the slot requested in W293 after a previously rejected approach.

## Game packets

Game IDs are decimal. The complete envelope starts with `86` and a big-endian
u16 ordinal. Read multibyte game fields in big-endian order. UTF denotes a
nonnegative i16 byte length followed by UTF-8. Frame labels such as A689
refer to the [two reference joins](#evidence-and-units).

| ID | Packet | Direction | Purpose |
| --- | --- | --- | --- |
| 1 | [Login](game-001-Login.md) | Client → server | Submit the game version and account credential after transport acceptance. |
| 2 | [LoginQueueRequest](game-002-LoginQueueRequest.md) | Both directions | Ask for loading queue admission and allow the client to start loading. |
| 3 | [LoginQueueDone](game-003-LoginQueueDone.md) | Both directions | Report elapsed loading time and confirm that the client may leave loading. |
| 4 | [LoadPlayerProfile](game-004-LoadPlayerProfile.md) | Both directions | Recover a validated survivor by slot and stop scanning at the first empty slot. |
| 5 | [CreatePlayer](game-005-CreatePlayer.md) | Both directions | Validate profession, trait budget and grants. Preserve supported injuries, first aid awards and [craft history](game-005-CreatePlayer.md#survival-and-craft-history) on reload. |
| 6 | [PlayerConnect](game-006-PlayerConnect.md) | Client → server | Request entry with a saved character and the client’s chunk grid width. |
| 7 | [ConnectedPlayer](game-007-ConnectedPlayer.md) | Server → client | Initialize the local character or introduce a survivor with [survival time](game-007-ConnectedPlayer.md#survival-time), safety, verified XP, speech color and faction flags. |
| 13 | [PlayerUpdateReliable](game-013-PlayerUpdateReliable.md) · [Movement collision](game-013-PlayerUpdateReliable.md#movement-collision) | Both directions | Report position and running state, interrupt self-treatment and relay validated motion. |
| 15 | [PlayerDataRequest](game-015-PlayerDataRequest.md) | Client → server | Request a visible survivor's current appearance. |
| 41 | [RequestZipList](game-041-RequestZipList.md) | Client → server | Request terrain chunks and report checksums for cached copies. |
| 42 | [NotRequiredInZip](game-042-NotRequiredInZip.md) | Server → client | Resolve pending chunk requests without transferring chunk contents. |
| 43 | [RequestData](game-043-RequestData.md) | Both directions | Transfer world settings, the [built-in world dictionary](game-043-RequestData.md#independent-server-definitions) and named loading resources, including multipart data and [map visibility](game-043-RequestData.md#map-visibility). · [cooperative slots](game-043-RequestData.md#cooperative-slots) |
| 100 | [TimeSync](game-100-TimeSync.md) | Both directions | Estimate the server clock offset from a timed round trip. |
| 102 | [AccessDenied](game-102-AccessDenied.md) | Server → client | Explain why the server refused game admission before disconnecting. |
| 105 | [PlayerTimeout](game-105-PlayerTimeout.md) | Server → client | Remove a departing survivor by online ID. |
| 117 | [SpawnRegion](game-117-SpawnRegion.md) | Server → client | Supply a named spawn region and its profession-specific starting positions. |
| 191 | [ClimateManagerPacket](game-191-ClimateManagerPacket.md) | Server → client | Supply light, visibility and dry weather from the shared world calendar. |
| 194 | [IsoRegionClientRequestFullUpdate](game-194-IsoRegionClientRequestFullUpdate.md) | Client → server | Request the full indoor region state during map initialization. |
| 209 | [SyncPerks](game-209-SyncPerks.md) | Both directions | Refresh observer Sneak, Strength and Fitness levels from a verified save. |
| 210 | [SyncEquippedRadioFreq](game-210-SyncEquippedRadioFreq.md) | Both directions | Report the frequencies of radios equipped by the local survivor. |
| 218 | [FishingData](game-218-FishingData.md) | Both directions | Initialize fishing seeds and the lists of disabled and baited points. |
| 269 | [InitPlayerChat](game-269-InitPlayerChat.md) | Server → client | Reset chat membership and declare the available tabs. |
| 270 | [PlayerJoinChat](game-270-PlayerJoinChat.md) | Server → client | Join public, private and committed faction channels. |
| 275 | [AddChatTab](game-275-AddChatTab.md) | Server → client | Enable the main tab after channel membership, including faction joins. |
| 277 | [PlayerConnectedToChat](game-277-PlayerConnectedToChat.md) | Server → client | Mark chat initialization complete before the local player arrives. |
| 294 | [RadioServerData](game-294-RadioServerData.md) | Both directions | Load the radio station directory and the radio silence flag. · shared station frequency |

## Two-player observations

See the [complete registry audit](../REGISTRY.md) for all 306 game IDs.

Two stock clients used Build 42.23.0 on IPv4 loopback with Steam disabled
on 2026-12-22. M and N used the official dedicated server. M includes first
joins and character replacement. N includes a reconnect, nearby movement,
inventory, exercise, chat and group changes. L and R used Ruzoid during
the earlier movement check, first together and then with a reconnect.
M and N overlap in time. Their counts cannot be added as unique traffic.

Each row links to one additional ID observed in these runs. This is an
evidence index. Only passing [fixture tests](../VERSION.md#readme-packet-coverage)
contribute to coverage. Counts use complete game messages after RakNet
reassembly and reliable record deduplication per connection and direction.
R means reliable unordered, U unreliable, RO reliable ordered, RS reliable
sequenced and US unreliable sequenced. Suffixes are channel numbers.
Frame numbers refer to the last fragment needed to read the message.

S used two stock clients against Ruzoid during service verification. It
adds two trading messages to the initial 115 observations.

T is a separate inventory check on 2026-12-22 using a stock 42.23.0
client and official dedicated server in no-Steam mode on loopback.
T607–747 covers [removing a garment](game-122-NetTimedAction.md),
[dropping and retrieving it](game-120-ItemTransaction.md#floor-to-inventory)
and putting it back on. The observation counts in M and N remain separate.
T3759–3903 adds [bag transfers](game-120-ItemTransaction.md#carried-containers).
U is the follow-up official capture starting on 2026-12-23. U1043 and
U1078 show [timed rejections](game-122-NetTimedAction.md#server-rejection).
T and U overlap in time. Their counts cannot be summed as unique traffic.
See the [inventory packet map](../../INVENTORY.md#inventory-packet-map)
for the related registry entries and ownership boundaries.

### Service run on Ruzoid

Both clients acknowledged local entry and received each other's introductions.
The observer saw both characters. Chat and animations were confirmed in the
running clients. The [text messages](game-273-ChatMessageToPlayer.md) and
[state transitions](game-087-State.md) have matching traffic. The clients
also exchanged medical request and consent (35, 36). These observations
do not establish a working health stream, trade or inventory transfer.

One client exited during a window focus change with a failure in
`glfw.dll`. The remaining client received [PlayerTimeout](game-105-PlayerTimeout.md)
at S3006. Both positions in the final character records matched the SQLite
columns. The database integrity check returned `ok`.

The [timed unequip](game-122-NetTimedAction.md) and
[floor transfer](game-120-ItemTransaction.md) · [Physical access](game-120-ItemTransaction.md#physical-access) changes followed S. The
[server tests](../../../crates/server/tests/unit/udp/replication/items.rs)
exercise storage, replies, cancellation, competing claims and reload.
Two simulated UDP peers also completed a belt transfer and restart. Stock client rendering
of these new item changes is **UNVERIFIED**.

### Implementation boundaries

The 117 rows in the observation table are historical records. The [coverage catalog](../coverage.toml)
tracks tested IDs. An ID may cover just one direction or one shape of a
larger exchange. Passing an encoder test alone does not establish that the
world simulates the corresponding mechanic.

| Area | Checked game IDs | Current server behavior |
| --- | --- | --- |
| Player services | 87, 106, 116, 147, 148, 177, 184, 187, 208, 304 | Status probe, verified membership, constrained visual transitions and cues, clock, online list, missing global tables and ordinary role |
| Chat and groups | 113, 213, 245–255, 257, 271–274, 278 | Private replies and tickets, public and direct text, durable factions, invitations, tags and member channels |
| Radio | 292, 293, 295, 297 | Proximity checks, listening reports, hourly weather text and stationary battery discharge. General device ownership and audio transport remain separate |
| Cooperative play and safety | 8, 9, 23, 35, 36, 45, 51, 55, 57 | Occupied or disabled slot refusals, medical consent and timed safety toggles. Slot replacement, PvP damage and zombie ownership need simulation |
| Environment | 38, 39, 108, 118, 119, 180, 183, 188, 192, 197, 215, 216, 223 | Map cell readiness, public texture symbols, private hidden authors, opt-in faction markers, dry entry weather, saved object changes and a successful-save shutdown notice. Door and window controls require trusted state |
| Inventory and actions | 16–19, 33, 120–124, 125, 126, 129, 132, 134, 136, 140–143, 149, 261–266 | Saved clock settings, held lights, placement, visuals, equipment, drop, pickup, schoolbags, object containers, [empty cartons](../../CARTONS.md) and [construction](../../CONSTRUCTION.md). Corpse access is denied. Trade invitations, offers, seals and atomic item settlement. |
| Vitals | 27, 28, 167–172, 175, 298 | Treatment and crafting updates, private snapshots, limited injury motion, bandage updates and glass contact. A client cannot grant itself experience, health or traits |
| Vehicles | 68–72, 75–86, 122, 198 | [Autonomous sedan](../../VEHICLES.md#operating-sedan), driving reports, cabin, sound, collision authority and parked wrecks. Towing links require a trailer. |
| Objects and events | 21, 24, 89, 94, 109, 110, 132, 137, 195, 201, 205, 211, 214, 287 | Limited blood marks, trade departure feedback, a private hotbar check, table lamps, plants, fridge overlays and a consented medical read. No arbitrary commands, object creation or combat damage |

Existing IDs 210 and 270 have additional radio and channel fixtures.
See the [fixture provenance](../../../crates/protocol/tests/fixtures/README.md)
and [server policies](../../SERVER.md#player-services).

| ID | Packet | Observed directions | Runs |
| --- | --- | --- | --- |
| 0 | [Checksum](game-000-Checksum.md) | Both directions | M, N |
| 8 | [ConnectCoop](game-008-ConnectCoop.md) | Client → server | M · [slot validation](game-008-ConnectCoop.md#occupied-primary-and-disabled-additional-slots) |
| 9 | [ConnectedCoop](game-009-ConnectedCoop.md) | Server → client | M · [negative reply](game-009-ConnectedCoop.md#negative-reply) |
| 16 | [HumanVisual](game-016-HumanVisual.md) | Both directions | M, N, U |
| 17 | [SyncClothing](game-017-SyncClothing.md) | Both directions | M, N, T, U, [replacement](game-122-NetTimedAction.md#replacing-a-worn-garment) |
| 18 | [SyncVisuals](game-018-SyncVisuals.md) · [Primary tool](game-018-SyncVisuals.md#primary-construction-tool) | Both directions | M, N, T, U, [replacement](game-122-NetTimedAction.md#replacing-a-worn-garment) |
| 19 | [Equip](game-019-Equip.md) · [Held tools](game-019-Equip.md#held-construction-tools) | Both directions | M, N, T, U |
| 21 | [HaloText](game-021-HaloText.md) | Server → client | N · [trade departure](game-021-HaloText.md#trade-partner-departure) |
| 22 | [PlayerDeath](game-022-PlayerDeath.md) | Server → client | M |
| 23 | [ChangeSafety](game-023-ChangeSafety.md) | Both directions | N, solo frames 76–98 · timed safety toggle |
| 24 | [BodyDamageUpdate](game-024-BodyDamageUpdate.md) | Both directions | N · one consented snapshot |
| 27 | [SyncPlayerStats](game-027-SyncPlayerStats.md) | Server → client | N · treatment delta |
| 28 | [SyncPlayerFields](game-028-SyncPlayerFields.md) | Server → client | N · [completed handcraft](game-028-SyncPlayerFields.md#completed-handcraft) |
| 35 | [RequestMedicalCheck](game-035-RequestMedicalCheck.md) | Both directions | N · nearby request with expiry and refusal |
| 36 | [AcceptMedicalCheck](game-036-AcceptMedicalCheck.md) | Both directions | N · one-use consent |
| 39 | [ServerMap](game-039-ServerMap.md) | Server → client | M, N · [13- and 15-chunk grids](game-039-ServerMap.md#live-grid-updates) |
| 40 | [SentChunk](game-040-SentChunk.md) | Server → client | M, N, [2,061 reassembled files](game-040-SentChunk.md#local-reference-check) · framing fixture |
| 45 | [ZombieList](game-045-ZombieList.md) | Server → client | M, N |
| 46 | [ZombieSimulationUnreliable](game-046-ZombieSimulationUnreliable.md) | Client → server | M, N |
| 47 | [ZombieSimulationReliable](game-047-ZombieSimulationReliable.md) | Client → server | M, N |
| 48 | [ZombieSynchronizationUnreliable](game-048-ZombieSynchronizationUnreliable.md) | Server → client | M, N |
| 49 | [ZombieSynchronizationReliable](game-049-ZombieSynchronizationReliable.md) | Server → client | M, N |
| 51 | [ZombieRequest](game-051-ZombieRequest.md) | Client → server | M, N |
| 52 | [ZombieStagger](game-052-ZombieStagger.md) | Both directions | M, N |
| 53 | [ZombieDeath](game-053-ZombieDeath.md) | Server → client | N |
| 55 | [ZombieControl](game-055-ZombieControl.md) | Server → client | M |
| 56 | [Thump](game-056-Thump.md) | Both directions | M, N |
| 57 | [ZombieFall](game-057-ZombieFall.md) | Client → server | M, N |
| 61 | [AnimalUpdateReliable](game-061-AnimalUpdateReliable.md) | Both directions | M, N |
| 62 | [AnimalUpdateUnreliable](game-062-AnimalUpdateUnreliable.md) | Server → client | M, N |
| 67 | [ManageAnimalTrackOnWorldMap](game-067-ManageAnimalTrackOnWorldMap.md) | Server → client | N |
| 68 | [VehicleRequest](game-068-VehicleRequest.md) | Client → server | M, N [request forms](game-068-VehicleRequest.md#observed-request-forms), [multiple vehicles](game-068-VehicleRequest.md#multiple-visible-vehicles) · [Active sedan requests](game-068-VehicleRequest.md#active-sedan-requests) |
| 69 | [VehicleFullUpdate](game-069-VehicleFullUpdate.md) | Server → client | M, N [component limits](game-069-VehicleFullUpdate.md#local-state), [client binding and passenger slots](game-069-VehicleFullUpdate.md#client-binding), [populated models](game-069-VehicleFullUpdate.md#populated-car), [parked wrecks](game-069-VehicleFullUpdate.md#parked-wrecks), [hood and trunk](game-069-VehicleFullUpdate.md#hood-and-trunk) · [headlights and horn](game-069-VehicleFullUpdate.md#headlights-and-horn), [stationary CarNormal](game-069-VehicleFullUpdate.md#stationary-carnormal), [battery and installed items](game-069-VehicleFullUpdate.md#installed-items), [engine and driver](game-069-VehicleFullUpdate.md#engine-and-driver), [initial brake indication](game-069-VehicleFullUpdate.md#initial-brake-indication), [driving session](../../VEHICLES.md#driving-session) · [trunk lock](game-069-VehicleFullUpdate.md#trunk-lock) · [vehicle cargo](game-069-VehicleFullUpdate.md#cargo) · [heater settings](game-069-VehicleFullUpdate.md#heater-settings) |
| 70 | [VehicleUpdate](game-070-VehicleUpdate.md) | Server → client | M, N [part identity](game-070-VehicleUpdate.md#local-state), [parked vehicle refresh](game-070-VehicleUpdate.md#periodic-passenger-updates), [combined updates](game-070-VehicleUpdate.md#combined-updates), [ignition and parts](game-070-VehicleUpdate.md#driving-session), [wreck authority](game-070-VehicleUpdate.md#stationary-wreck-authority), [headlights and horn](game-070-VehicleUpdate.md#headlights-and-horn), [driver stoplights](game-070-VehicleUpdate.md#driver-stoplights), [hood and trunk](game-070-VehicleUpdate.md#hood-and-trunk) · [CarNormal updates](game-070-VehicleUpdate.md#carnormal-updates) · [trunk lock](game-070-VehicleUpdate.md#trunk-lock) · [heater control](game-070-VehicleUpdate.md#heater-control) |
| 75 | [VehicleTowingState](game-075-VehicleTowingState.md) | Server → client | M, N · [empty towing map](game-075-VehicleTowingState.md#initial-registration) |
| 76 | [VehicleRemove](game-076-VehicleRemove.md) | Server → client | M, N · private relevance reply, IDs 0–32766 · [Sedan relevance](game-076-VehicleRemove.md#sedan-relevance) |
| 87 | [State](game-087-State.md) · [Window and fence entries](game-087-State.md#single-edge-climb-entries) | Both directions | L, M, N, R |
| 89 | [SmashWindow](game-089-SmashWindow.md) | Both directions | M, N [paired window action](game-089-SmashWindow.md#observed-action), [blocked landing](game-089-SmashWindow.md#pane-over-a-bed), [both sides](game-089-SmashWindow.md#timed-strikes-from-either-side) · [facades](game-089-SmashWindow.md#facade-panes) · [multilevel windows](game-089-SmashWindow.md#multilevel-windows) · [corner panes](game-089-SmashWindow.md#multiple-panes-on-one-square) |
| 90 | [EatFood](game-090-EatFood.md) | Server → client | N · [portion and ownership](game-090-EatFood.md#consumption-authority) |
| 94 | [AddBlood](game-094-AddBlood.md) | Server → client | M, N · [bleeding on verified floors](game-094-AddBlood.md#bleeding-on-verified-floors) |
| 97 | [EatBody](game-097-EatBody.md) | Both directions | M |
| 106 | [SyncClock](game-106-SyncClock.md) | Server → client | M, N · persistent active time |
| 107 | [SandboxOptions](game-107-SandboxOptions.md) | Both directions | N |
| 109 | [MessageForAdmin](game-109-MessageForAdmin.md) | Server → client | N |
| 110 | [MetaData](game-110-MetaData.md) | Server → client | M, N · empty registries |
| 113 | [ReceiveCommand](game-113-ReceiveCommand.md) | Client → server | N |
| 114 | [ReloadOptions](game-114-ReloadOptions.md) | Server → client | N |
| 118 | [WorldMapPlayerPosition](game-118-WorldMapPlayerPosition.md) | Both directions | N · [faction markers](game-118-WorldMapPlayerPosition.md#faction-markers) |
| 120 | [ItemTransaction](game-120-ItemTransaction.md) · [Tool transfers](game-120-ItemTransaction.md#construction-tool-transfers) · [Simple item pairs](game-120-ItemTransaction.md#two-rags-in-one-transaction) · [Clothing rack deposits](game-120-ItemTransaction.md#clothing-rack-deposits) | Both directions | M, N, T, U, [V and W transfers](game-120-ItemTransaction.md#direct-transfers-involving-stationary-storage), solo rag deposit and withdrawal · [vehicle cargo](game-120-ItemTransaction.md#carnormal-cargo), [exterior access and settlement](game-120-ItemTransaction.md#vehicle-access-and-settlement) |
| 121 | [GeneralAction](game-121-GeneralAction.md) | Client → server | N, R, S, T, U · timed window cancellation |
| 122 | [NetTimedAction](game-122-NetTimedAction.md) · [Equipping tools](game-122-NetTimedAction.md#equipping-construction-tools) · [Demolition and barricades](game-122-NetTimedAction.md#demolition-and-barricades) · [One-input crafting](game-122-NetTimedAction.md#one-input-handcraft-requests) | Both directions | L, M, N, R, S, T, U, [V furniture](game-122-NetTimedAction.md#moving-stationary-furniture), [solo cotton](game-122-NetTimedAction.md#ripping-clean-cotton), [solo window](game-122-NetTimedAction.md#building-window-request), [pane over a bed](game-122-NetTimedAction.md#window-above-a-bed), [solo dressing](game-122-NetTimedAction.md#applying-a-rag-to-oneself), [curtain, pane and radio](game-122-NetTimedAction.md#curtain-pane-and-radio-requests), [exercise and rest](game-122-NetTimedAction.md#exercise-and-rest-requests), [drinking, appliances and plowing](game-122-NetTimedAction.md#drinking-appliances-and-plowing), [vehicle doors](game-122-NetTimedAction.md#vehicle-door-actions) · [window and curtain completion](game-122-NetTimedAction.md#window-and-curtain-completion) · [passenger door names](game-122-NetTimedAction.md#passenger-door-names) · [hood and trunk](game-122-NetTimedAction.md#hood-and-trunk-requests) · [Active sedan doors](game-122-NetTimedAction.md#active-sedan-doors) · [hood and trunk](game-122-NetTimedAction.md#body-panel-handling) · [Door and panel approach](game-122-NetTimedAction.md#panel-approach) · [engine requests](game-122-NetTimedAction.md#driver-engine-requests) · [first indoor opening](game-122-NetTimedAction.md#first-indoor-opening) · [trunk lock](game-122-NetTimedAction.md#trunk-lock-requests) · [commercial glass](game-122-NetTimedAction.md#commercial-glass-and-wall-mounted-objects), [door presentation](game-122-NetTimedAction.md#carnormal-door-presentation) · [multilevel windows](game-122-NetTimedAction.md#multilevel-windows) |
| 125 | [AddInventoryItemToContainer](game-125-AddInventoryItemToContainer.md) · [Construction tools](game-125-AddInventoryItemToContainer.md#pristine-construction-tools) · [Catalog supplies](game-125-AddInventoryItemToContainer.md#catalog-materials-and-supplies) · [Pairs](game-125-AddInventoryItemToContainer.md#paired-transfers) | Server → client | M, N, T, U, [returning a dressing](game-122-NetTimedAction.md#removing-a-rag) · trade settlement · [vehicle cargo](game-125-AddInventoryItemToContainer.md#vehicle-cargo) |
| 126 | [RemoveInventoryItemFromContainer](game-126-RemoveInventoryItemFromContainer.md) · [Craft input](game-126-RemoveInventoryItemFromContainer.md#craft-input) · [Pairs](game-126-RemoveInventoryItemFromContainer.md#paired-transfers) | Server → client | M, N, T, U · [consumed rag](game-126-RemoveInventoryItemFromContainer.md#self-treatment) · trade settlement · [vehicle cargo](game-126-RemoveInventoryItemFromContainer.md#vehicle-cargo) |
| 129 | [AddItemToMap](game-129-AddItemToMap.md) · [Wooden construction](game-129-AddItemToMap.md#wooden-construction) | Server → client | M, N, T, U |
| 132 | [RemoveItemFromSquare](game-132-RemoveItemFromSquare.md) · [Removing construction](game-132-RemoveItemFromSquare.md#removing-construction) | Server → client | N, T |
| 134 | [RequestItemsForContainer](game-134-RequestItemsForContainer.md) · [Physical access](game-134-RequestItemsForContainer.md#physical-access) · [Additional storage](game-134-RequestItemsForContainer.md#additional-stationary-storage) · [Appliances](game-134-RequestItemsForContainer.md#appliance-storage-and-nearby-devices) · [Shared object order](game-134-RequestItemsForContainer.md#shared-object-order) · [Passive trough references](game-134-RequestItemsForContainer.md#passive-trough-references) · [Catalog loot](game-134-RequestItemsForContainer.md#catalog-loot) | Client → server | N, [V and W stationary access](game-134-RequestItemsForContainer.md#stationary-object-contents) |
| 136 | [ItemStats](game-136-ItemStats.md) | Server → client observed, client → server source | M, N · [held light reports](game-136-ItemStats.md#held-light-reports) |
| 137 | [AddBrokenGlass](game-137-AddBrokenGlass.md) | Both directions | M, N [paired glass placement](game-137-AddBrokenGlass.md#placement), [direction and occupancy](game-137-AddBrokenGlass.md#direction-and-occupancy) · [facades](game-137-AddBrokenGlass.md#facade-panes) · [multilevel windows](game-137-AddBrokenGlass.md#multilevel-windows) · [movable furniture](game-137-AddBrokenGlass.md#movable-furniture) |
| 144 | [GlobalObjects](game-144-GlobalObjects.md) | Both directions | M, N |
| 149 | [SyncItemFields](game-149-SyncItemFields.md) | Both directions | N · private check for simple root instances |
| 152 | [PlayerHit](game-152-PlayerHit.md) | Both directions | M, N, [solo shove miss](game-152-PlayerHit.md#solo-shove-miss) |
| 159 | [ZombieHitPlayer](game-159-ZombieHitPlayer.md) | Client → server | M |
| 163 | [ZombieHitThumpable](game-163-ZombieHitThumpable.md) | Both directions | M, N |
| 167 | [PlayerDamage](game-167-PlayerDamage.md) | Server → client | M, N · owner carry limit and injuries on entry, [window strike with a held supply](game-167-PlayerDamage.md#bare-handed-window-strike) and [rag dressing](game-167-PlayerDamage.md#rag-dressing) · periodic owner state · full dressing correction |
| 168 | [PlayerStats](game-168-PlayerStats.md) | Server → client | M, N · panic after self-treatment · periodic saved stats |
| 169 | [PlayerHealth](game-169-PlayerHealth.md) | Server → client | M, N · owner health on entry · periodic owner health |
| 170 | [PlayerInjuries](game-170-PlayerInjuries.md) | Server → client | M, N · injury state, [indoor floor index](game-170-PlayerInjuries.md#map-derived-indoor-floor-selection) |
| 171 | [PlayerEffects](game-171-PlayerEffects.md) | Server → client | M, N · private status · periodic effects |
| 172 | [PlayerXp](game-172-PlayerXp.md) | Server → client | M, N · owner XP on entry and first aid awards · periodic owner XP |
| 173 | [AttackCollisionCheckPacket](game-173-AttackCollisionCheckPacket.md) | Client → server | M, N, [solo shove check](game-173-AttackCollisionCheckPacket.md#solo-shove-check) |
| 177 | [PlaySound](game-177-PlaySound.md) | Both directions | M, N, R, S, V, [solo shove cue](game-177-PlaySound.md#solo-shove-cue), [curtain removal](game-177-PlaySound.md#curtain-removal-cue) |
| 180 | [WorldSoundPacket](game-180-WorldSoundPacket.md) | Both directions | M, N |
| 183 | [PlayWorldSound](game-183-PlayWorldSound.md) | Both directions | M, N |
| 184 | [StopSound](game-184-StopSound.md) | Both directions | M, N, R |
| 186 | [Statistics](game-186-Statistics.md) | Both directions | N |
| 187 | [ScoreboardUpdate](game-187-ScoreboardUpdate.md) | Both directions | L, M, N, R |
| 188 | [Weather](game-188-Weather.md) | Server → client | M, N · [entry weather](game-188-Weather.md#entry-weather-and-erosion) |
| 192 | [SyncPuddles](game-192-SyncPuddles.md) | Server → client | M, N |
| 193 | [IsoRegionServerPacket](game-193-IsoRegionServerPacket.md) | Server → client | M, N |
| 195 | [SyncNonPvpZone](game-195-SyncNonPvpZone.md) | Both directions | N |
| 197 | [SyncIsoObject](game-197-SyncIsoObject.md) · [Wooden wall health](game-197-SyncIsoObject.md#wooden-wall-health) | Both directions | M, N, V721, [solo frame 375](game-197-SyncIsoObject.md#two-reports-for-one-door), [garage](game-197-SyncIsoObject.md#four-garage-sections) and [oven](game-197-SyncIsoObject.md#oven-settings) · simple door controls · [pane and curtain](game-197-SyncIsoObject.md#intact-window-and-attached-curtain) · [first indoor opening](game-197-SyncIsoObject.md#first-indoor-opening) · [multilevel windows](game-197-SyncIsoObject.md#multilevel-windows), [map doors](game-197-SyncIsoObject.md#map-door-activation), [garage groups](game-197-SyncIsoObject.md#indexed-garage-groups), [gates and double doors](game-197-SyncIsoObject.md#additional-single-leaves-and-double-doors) |
| 198 | [ClientCommand](game-198-ClientCommand.md) | Both directions | L, M, N, R. [headlights and horn](game-198-ClientCommand.md#headlight-and-horn-commands), [Driver stoplights](game-198-ClientCommand.md#driver-stoplights) and [keyboard ignition](game-198-ClientCommand.md#vehicle-ignition) captured on the Ruzoid drive. · [heater command](game-198-ClientCommand.md#heater-command) |
| 199 | [ObjectModData](game-199-ObjectModData.md) | Both directions | M, N, [V hotbar](game-199-ObjectModData.md#private-equipment-reconciliation) |
| 200 | [ObjectChange](game-200-ObjectChange.md) · [Wooden barricades](game-200-ObjectChange.md#wooden-barricade-state) | Server → client | M, N |
| 201 | [BloodSplatter](game-201-BloodSplatter.md) | Server → client | M, N · [death effect](game-201-BloodSplatter.md#death-effect) |
| 202 | [ZombieDescriptors](game-202-ZombieDescriptors.md) | Server → client | M |
| 205 | [UpdateItemSprite](game-205-UpdateItemSprite.md) | Server → client | M, indexed indoor plants |
| 208 | [GetModData](game-208-GetModData.md) | Client → server | L, M, N, R |
| 211 | [UpdateOverlaySprite](game-211-UpdateOverlaySprite.md) | Server → client | M, industrial fridge contents |
| 214 | [SyncCustomLightSettings](game-214-SyncCustomLightSettings.md) | Server → client | N · [table lamps](game-214-SyncCustomLightSettings.md#independent-table-lamps), [dresser lamps](game-214-SyncCustomLightSettings.md#indexed-dresser-lamps) |
| 215 | [ChunkObjectStateResponse](game-215-ChunkObjectStateResponse.md) | Server → client | M, N, [door and window records](game-215-ChunkObjectStateResponse.md#local-reference-check), saved lock state · persisted door and window states |
| 216 | [ChunkObjectStateRequest](game-216-ChunkObjectStateRequest.md) | Client → server | L, M, N, R, T, U, [V and W chunk grids](game-216-ChunkObjectStateRequest.md#interpretation), lock query · door and window query · [multilevel windows](game-216-ChunkObjectStateRequest.md#multilevel-windows), [garage groups](game-216-ChunkObjectStateRequest.md#garage-groups), [linked double doors](game-216-ChunkObjectStateRequest.md#linked-double-doors) |
| 220 | [AddItemInInventory](game-220-AddItemInInventory.md) | Server → client | N |
| 222 | [Cheats](game-222-Cheats.md) | Both directions | N |
| 223 | [Teleport](game-223-Teleport.md) · [Blocked step](game-223-Teleport.md#blocked-step) | Server → client | N |
| 229 | [PVPEvents](game-229-PVPEvents.md) | Both directions | N |
| 245 | [FactionInvite](game-245-FactionInvite.md) | Both directions | N · targeted owner invitation |
| 246 | [FactionAccept](game-246-FactionAccept.md) | Both directions | N · durable acceptance |
| 249 | [FactionChangeTag](game-249-FactionChangeTag.md) | Client → server | N · owner tag and color |
| 252 | [FactionCreate](game-252-FactionCreate.md) | Client → server | N · unique account membership |
| 253 | [FactionSync](game-253-FactionSync.md) | Server → client | N · committed roster and tag · revised membership |
| 255 | [AddTicket](game-255-AddTicket.md) | Client → server | N |
| 257 | [ViewTickets](game-257-ViewTickets.md) | Both directions | N |
| 261 | [RequestTrading](game-261-RequestTrading.md) | Both directions | S client request · invitation relay derived from client code · live invitation |
| 266 | [TradingUIUpdateState](game-266-TradingUIUpdateState.md) | Both | S · close pending invitation · [seals and settlement](game-266-TradingUIUpdateState.md#agreement-and-closure) |
| 272 | [ChatMessageFromPlayer](game-272-ChatMessageFromPlayer.md) | Client → server | M, N · authorized channel lookup |
| 273 | [ChatMessageToPlayer](game-273-ChatMessageToPlayer.md) | Server → client | M, N · member-only routing |
| 274 | [PlayerStartPMChat](game-274-PlayerStartPMChat.md) | Client → server | N · private opens and missing recipients |
| 287 | [SafezoneClaim](game-287-SafezoneClaim.md) | Client → server | N |
| 292 | [WaveSignal](game-292-WaveSignal.md) | Server → client | M, N · [hourly weather](game-292-WaveSignal.md#hourly-weather) |
| 293 | [PlayerListensChannel](game-293-PlayerListensChannel.md) | Client → server | M, N · [emergency channel](game-293-PlayerListensChannel.md#dynamic-emergency-channel) |
| 295 | [RadioDeviceDataState](game-295-RadioDeviceDataState.md) | Server → client | M, N · [stationary batteries](game-295-RadioDeviceDataState.md#stationary-receivers-on-battery-power) |
| 297 | [SyncRadioData](game-297-SyncRadioData.md) | Both directions | L, M, N, R |
| 298 | [BodyPartSync](game-298-BodyPartSync.md) | Server → client | N · dressing fields |
| 301 | [GameEntity](game-301-GameEntity.md) | Server → client | M |
| 304 | [PlayerRole](game-304-PlayerRole.md) | Server → client | M, N |
| 305 | [DebugRemoveItem](game-305-DebugRemoveItem.md) | Client → server | N |

## Additional source layouts

The following IDs are outside the earlier capture tables. Directions come
from the Build 42.23.0 dispatchers, including loading and direct handlers.
See the [registry](../REGISTRY.md) for all 306 entries and evidence tiers.
The [reference reader](../../../crates/protocol/src/reference.rs) supports
structural checks and the explicit handlers listed in the registry. Each linked page gives the accepted form and its limits.
A synthetic example leaves compatibility with stock traffic **UNVERIFIED**.

| ID | Name | Direction or parent |
| ---: | --- | --- |
| 10 | [GoogleAuthKey](game-010-GoogleAuthKey.md) | Both |
| 11 | [GoogleAuth](game-011-GoogleAuth.md) | Client to server |
| 12 | [GoogleAuthRequest](game-012-GoogleAuthRequest.md) | Server to loading client |
| 14 | [PlayerUpdateUnreliable](game-014-PlayerUpdateUnreliable.md) · [Movement collision](game-014-PlayerUpdateUnreliable.md#movement-collision) | Both · admitted primary movement |
| 20 | [AddXPMultiplier](game-020-AddXPMultiplier.md) | Server to client |
| 25 | [GameCharacterAttachedItem](game-025-GameCharacterAttachedItem.md) | Both |
| 26 | [VariableSync](game-026-VariableSync.md) | Both |
| 29 | [ForageItemFound](game-029-ForageItemFound.md) | Client to server |
| 30 | [ForageRequestZone](game-030-ForageRequestZone.md#reference-layout) | Client to server |
| 31 | [ForagePool](game-031-ForagePool.md) | Server to client |
| 32 | [ForageSpot](game-032-ForageSpot.md) | Client to server |
| 33 | [PlayerDropHeldItems](game-033-PlayerDropHeldItems.md) | Client to server · one held root item |
| 34 | [ClothingWetness](game-034-ClothingWetness.md) | Server to client |
| 37 | [RejectMedicalCheck](game-037-RejectMedicalCheck.md) | Client to server · pending invitation only |
| 38 | [HiddenAuthors](game-038-HiddenAuthors.md) | Both · per-account visibility |
| 44 | [ChunkNotReady](game-044-ChunkNotReady.md) | Server to client |
| 50 | [ZombieDeleteOnClient](game-050-ZombieDeleteOnClient.md) | Server to client |
| 54 | [SlowFactor](game-054-SlowFactor.md) | Server to client |
| 58 | [AnimalCommand](game-058-AnimalCommand.md) | Both |
| 59 | [AnimalOwnership](game-059-AnimalOwnership.md) | Server to client |
| 60 | [AnimalPacket](game-060-AnimalPacket.md) | Both |
| 63 | [AnimalEvent](game-063-AnimalEvent.md) | Both |
| 64 | [AnimalDeath](game-064-AnimalDeath.md) | Server to client |
| 65 | [AnimalTracks](game-065-AnimalTracks.md) | Both |
| 66 | [AddTrack](game-066-AddTrack.md) | Server to client |
| 71 | [VehiclePhysicsReliable](game-071-VehiclePhysicsReliable.md) | Both · client driving samples · [Driver validation](game-071-VehiclePhysicsReliable.md#driver-validation) · [Swept ground checks](game-071-VehiclePhysicsReliable.md#swept-ground-checks) |
| 72 | [VehiclePhysicsUnreliable](game-072-VehiclePhysicsUnreliable.md) | Both · driving and [zero wheels](game-072-VehiclePhysicsUnreliable.md#zero-wheels) · [Active driver](game-072-VehiclePhysicsUnreliable.md#active-driver) · [Ground checks](game-071-VehiclePhysicsReliable.md#swept-ground-checks) |
| 73 | [VehicleTowingAttach](game-073-VehicleTowingAttach.md) | Server to client · new towing link |
| 74 | [VehicleTowingDetach](game-074-VehicleTowingDetach.md) | Server to client · remove an existing towing link |
| 77 | [VehicleCollide](game-077-VehicleCollide.md) | Client to server · collision authority · [stationary wrecks](game-077-VehicleCollide.md#stationary-wrecks) |
| 78 | [VehiclePassengerPosition](game-078-VehiclePassengerPosition.md#build-42230-capture) | Both · client placement in frame 3848 · [Seated placement](game-078-VehiclePassengerPosition.md#seated-placement) · [CarNormal placement](game-078-VehiclePassengerPosition.md#carnormal-placement) |
| 79 | [VehiclePassengerRequest](game-079-VehiclePassengerRequest.md) | Passenger to server, local chunk availability |
| 80 | [VehiclePassengerResponse](game-080-VehiclePassengerResponse.md) | Server to the current driver only |
| 81 | [VehicleEnter](game-081-VehicleEnter.md#build-42230-capture) | Both · entry in frames 3840–3841 · [occupied seats](game-081-VehicleEnter.md#occupied-seats) · [Live sedan entry](game-081-VehicleEnter.md#live-sedan-entry) · [Exterior approach](game-081-VehicleEnter.md#exterior-approach) · [CarNormal geometry](game-081-VehicleEnter.md#carnormal-geometry) |
| 82 | [VehicleExit](game-082-VehicleExit.md#build-42230-capture) | Both · exit in frames 4677 and 4679 · [conflict correction](game-082-VehicleExit.md#conflict-correction) · [Live sedan exit](game-082-VehicleExit.md#live-sedan-exit) · [Obstructed exit](game-082-VehicleExit.md#obstructed-exit) · [CarNormal exit](game-082-VehicleExit.md#carnormal-exit) |
| 83 | [VehicleSwitchSeat](game-083-VehicleSwitchSeat.md#build-42230-capture) | Both · switch in frames 3889 and 3891 · [contested destination](game-083-VehicleSwitchSeat.md#contested-destination) · [Live sedan switch](game-083-VehicleSwitchSeat.md#live-sedan-switch) · [CarNormal transitions](game-083-VehicleSwitchSeat.md#carnormal-transitions) |
| 84 | [VehicleSoundAddVehicle](game-084-VehicleSoundAddVehicle.md) | Server to client. Introduce an audible sedan |
| 85 | [VehicleSoundRemoveVehicle](game-085-VehicleSoundRemoveVehicle.md) | Server to client. Remove a silent or distant vehicle sound |
| 86 | [VehicleSoundUpdateVehicle](game-086-VehicleSoundUpdateVehicle.md) | Server to client. Update a listener's changed engine and motion parameters |
| 88 | [Helicopter](game-088-Helicopter.md) | Server to client |
| 91 | [Drink](game-091-Drink.md) | Client to server · [resource authority](game-091-Drink.md#resource-authority) |
| 92 | [BurnCorpse](game-092-BurnCorpse.md) | Client to server |
| 93 | [SneezeCough](game-093-SneezeCough.md) | Server to client |
| 95 | [RemoveBlood](game-095-RemoveBlood.md) | Both |
| 96 | [WakeUpPlayer](game-096-WakeUpPlayer.md) | Both |
| 98 | [ReadAnnotedMap](game-098-ReadAnnotedMap.md) | Client to server |
| 99 | [ZombieHelmetFalling](game-099-ZombieHelmetFalling.md) | Server to client |
| 101 | [SetMultiplier](game-101-SetMultiplier.md) | Server to client |
| 103 | [StartPause](game-103-StartPause.md) | Server to client |
| 104 | [StopPause](game-104-StopPause.md) | Server to client |
| 108 | [ServerQuit](game-108-ServerQuit.md) | Server to client · [save barrier](game-108-ServerQuit.md#save-barrier) |
| 111 | [MetaGrid](game-111-MetaGrid.md) | Server to client |
| 112 | [WorldMessage](game-112-WorldMessage.md) | Client to server |
| 115 | [Kicked](game-115-Kicked.md) | Server to client |
| 116 | [Ping](game-116-Ping.md) | Both · private pre-login status probe |
| 119 | [WorldMap](game-119-WorldMap.md) | Both · [public textures](game-119-WorldMap.md#public-texture-records), author-only updates and withdrawal |
| 123 | [BuildAction](game-123-BuildAction.md) · [Building entities](game-123-BuildAction.md#building-entities) | Both · construction request |
| 124 | [FishingAction](game-124-FishingAction.md) | Both · fishing request |
| 127 | [ReplaceInventoryItemInContainer](game-127-ReplaceInventoryItemInContainer.md) | Server to client |
| 128 | [SyncItemDelete](game-128-SyncItemDelete.md) | Server to client |
| 130 | [AddObjectToMap](game-130-AddObjectToMap.md) | Both |
| 131 | [AddCorpseToMap](game-131-AddCorpseToMap.md) | Server to client |
| 133 | [RemoveCorpseFromMap](game-133-RemoveCorpseFromMap.md) | Both |
| 135 | [RemoveContestedItemsFromInventory](game-135-RemoveContestedItemsFromInventory.md) | Server to client · [contested removal](game-135-RemoveContestedItemsFromInventory.md#contested-removal) |
| 138 | [AddExplosiveTrap](game-138-AddExplosiveTrap.md) | Server to client |
| 139 | [SledgehammerDestroy](game-139-SledgehammerDestroy.md) | Both |
| 140 | [SyncPlayerAlarmClock](game-140-SyncPlayerAlarmClock.md) | Both · owned clock |
| 141 | [SyncWorldAlarmClock](game-141-SyncWorldAlarmClock.md) · [Physical access](game-141-SyncWorldAlarmClock.md#physical-access) | Both · ground clock |
| 142 | [SyncExtendedPlacement](game-142-SyncExtendedPlacement.md) · [Physical access](game-142-SyncExtendedPlacement.md#physical-access) | Both · loose item placement |
| 143 | [SyncItemActivated](game-143-SyncItemActivated.md) | Both · [held flashlight](game-143-SyncItemActivated.md#held-lights) |
| 145 | [ReceiveModData](game-145-ReceiveModData.md) | Both |
| 146 | [ReceiveContainerModData](game-146-ReceiveContainerModData.md) · [Physical access](game-146-ReceiveContainerModData.md#physical-access) | Both |
| 147 | [GlobalModData](game-147-GlobalModData.md) | Both · private missing-table response |
| 148 | [GlobalModDataRequest](game-148-GlobalModDataRequest.md) | Client to server · named lookup |
| 150 | [SyncItemModData](game-150-SyncItemModData.md) | Server to client |
| 151 | [SyncHandWeaponFields](game-151-SyncHandWeaponFields.md) | Server to client |
| 153 | [PlayerHitSquare](game-153-PlayerHitSquare.md) | Nested in 152 · [solo shove miss](game-152-PlayerHit.md#solo-shove-miss) |
| 154 | [PlayerHitObject](game-154-PlayerHitObject.md) | Nested in 152 |
| 155 | [PlayerHitVehicle](game-155-PlayerHitVehicle.md) | Nested in 152 |
| 156 | [PlayerHitZombie](game-156-PlayerHitZombie.md) | Nested in 152 |
| 157 | [PlayerHitPlayer](game-157-PlayerHitPlayer.md) | Nested in 152 |
| 158 | [PlayerHitAnimal](game-158-PlayerHitAnimal.md) | Nested in 152 |
| 160 | [AnimalHitPlayer](game-160-AnimalHitPlayer.md) | Server to client |
| 161 | [AnimalHitAnimal](game-161-AnimalHitAnimal.md) | Server to client |
| 162 | [AnimalHitThumpable](game-162-AnimalHitThumpable.md) | Server to client |
| 164 | [VehicleHitZombie](game-164-VehicleHitZombie.md) | Both |
| 165 | [VehicleHitPlayer](game-165-VehicleHitPlayer.md) | Both |
| 166 | [VehicleHitAnimal](game-166-VehicleHitAnimal.md) | Client to server |
| 174 | [PlayerEmptyShot](game-174-PlayerEmptyShot.md) | Both · [ranged attack requirement](game-174-PlayerEmptyShot.md#ranged-attack-requirement) |
| 175 | [PlayerSteppedOnGlass](game-175-PlayerSteppedOnGlass.md) | Client to server · verified on-foot barefoot entry on glass, excluding riders · [multilevel windows](game-175-PlayerSteppedOnGlass.md#multilevel-windows) |
| 176 | [HitStatistic](game-176-HitStatistic.md) | Server to client · [ranged counters](game-176-HitStatistic.md#ranged-counters) |
| 178 | [RangedWeaponSound](game-178-RangedWeaponSound.md) | Both |
| 179 | [LoopedRangedWeaponSound](game-179-LoopedRangedWeaponSound.md) | Both |
| 181 | [AddAmbient](game-181-AddAmbient.md) | Server to client |
| 182 | [ZombieSound](game-182-ZombieSound.md) | Server to client |
| 185 | [PlaySoundEveryPlayer](game-185-PlaySoundEveryPlayer.md) | Server to client |
| 189 | [StartRain](game-189-StartRain.md) | Server to client |
| 190 | [StopRain](game-190-StopRain.md) | Server to client |
| 196 | [SyncThumpable](game-196-SyncThumpable.md) | Both |
| 203 | [StartFire](game-203-StartFire.md) | Server to client |
| 204 | [StopFire](game-204-StopFire.md) | Both |
| 206 | [SendCustomColor](game-206-SendCustomColor.md) | Server to client |
| 207 | [SyncCompost](game-207-SyncCompost.md) | Both |
| 212 | [AddAlarm](game-212-AddAlarm.md) | Server to client |
| 213 | [ChangeTextColor](game-213-ChangeTextColor.md) | Both · admitted survivor speech color |
| 217 | [StartFishSplash](game-217-StartFishSplash.md) | Both |
| 219 | [ToxicBuilding](game-219-ToxicBuilding.md) | Server to client |
| 221 | [PlayerInventory](game-221-PlayerInventory.md) | Both |
| 224 | [InventoryRequestItem](game-224-InventoryRequestItem.md) | Client to server |
| 225 | [InventoryRemoveItem](game-225-InventoryRemoveItem.md) | Client to server |
| 226 | [InventoryUpdateItem](game-226-InventoryUpdateItem.md) | Client to server |
| 227 | [ChangePlayerStats](game-227-ChangePlayerStats.md) | Both |
| 228 | [NetworkUsers](game-228-NetworkUsers.md) | Server to client |
| 230 | [RequestNetworkUsers](game-230-RequestNetworkUsers.md) | Client to server |
| 231 | [NetworkUserAction](game-231-NetworkUserAction.md) | Client to server |
| 232 | [BanUnbanUserAction](game-232-BanUnbanUserAction.md) | Client to server |
| 233 | [TeleportUserAction](game-233-TeleportUserAction.md) | Client to server |
| 234 | [TeleportToHimUserAction](game-234-TeleportToHimUserAction.md) | Client to server |
| 235 | [Roles](game-235-Roles.md) | Server to client |
| 236 | [RequestRoles](game-236-RequestRoles.md) | Client to server |
| 237 | [RolesEdit](game-237-RolesEdit.md) | Client to server |
| 238 | [RequestUserLog](game-238-RequestUserLog.md) | Both |
| 239 | [AddUserlog](game-239-AddUserlog.md) | Client to server |
| 240 | [RemoveUserlog](game-240-RemoveUserlog.md) | Client to server |
| 241 | [AddWarningPoint](game-241-AddWarningPoint.md) | Client to server |
| 242 | [ConstructedZone](game-242-ConstructedZone.md) | Both |
| 243 | [RegisterZone](game-243-RegisterZone.md) | Both |
| 244 | [SyncZone](game-244-SyncZone.md) | Both |
| 247 | [FactionRemoveMember](game-247-FactionRemoveMember.md) | Client to server · member exit or removal |
| 248 | [FactionChangeOwner](game-248-FactionChangeOwner.md) | Client to server · transfer to an online member |
| 250 | [FactionChangeTitle](game-250-FactionChangeTitle.md) | Both · committed title change |
| 251 | [FactionDisband](game-251-FactionDisband.md) | Both · committed dissolution |
| 254 | [FactionStats](game-254-FactionStats.md) | Both · session preferences |
| 256 | [ViewedTicket](game-256-ViewedTicket.md) | Client to server |
| 258 | [RemoveTicket](game-258-RemoveTicket.md) | Client to server |
| 259 | [ViewBannedIPs](game-259-ViewBannedIPs.md) | Both |
| 260 | [ViewBannedSteamIDs](game-260-ViewBannedSteamIDs.md) | Both |
| 262 | [AcceptTrading](game-262-AcceptTrading.md) | Both · open a pair |
| 263 | [RejectTrading](game-263-RejectTrading.md) | Both · invitation rejection |
| 264 | [TradingUIAddItem](game-264-TradingUIAddItem.md) | Both · owned offers |
| 265 | [TradingUIRemoveItem](game-265-TradingUIRemoveItem.md) | Both · withdrawal |
| 267 | [WarStateSync](game-267-WarStateSync.md) | Client to server |
| 268 | [WarSync](game-268-WarSync.md) | Server to client |
| 271 | [PlayerLeaveChat](game-271-PlayerLeaveChat.md) | Server to client · faction and whisper revocation |
| 276 | [RemoveChatTab](game-276-RemoveChatTab.md) | Server to client |
| 278 | [PlayerNotFound](game-278-PlayerNotFound.md) | Server to client · private reply on lookup miss |
| 279 | [SafehouseInvite](game-279-SafehouseInvite.md) | Both |
| 280 | [SafehouseAccept](game-280-SafehouseAccept.md) | Both |
| 281 | [SafehouseChangeMember](game-281-SafehouseChangeMember.md) | Client to server |
| 282 | [SafehouseChangeOwner](game-282-SafehouseChangeOwner.md) | Client to server |
| 283 | [SafehouseChangeRespawn](game-283-SafehouseChangeRespawn.md) | Client to server |
| 284 | [SafehouseChangeTitle](game-284-SafehouseChangeTitle.md) | Client to server |
| 285 | [SafehouseRelease](game-285-SafehouseRelease.md) | Both |
| 286 | [SafehouseClaim](game-286-SafehouseClaim.md) | Client to server |
| 288 | [SafehouseSync](game-288-SafehouseSync.md) | Server to client |
| 289 | [PopmanDebugCommand](game-289-PopmanDebugCommand.md) | Both |
| 290 | [ServerDebugInfo](game-290-ServerDebugInfo.md) | Both |
| 291 | [ServerLOS](game-291-ServerLOS.md) | Both |
| 296 | [RadioPostSilenceEvent](game-296-RadioPostSilenceEvent.md) | Server to client |
| 299 | [DebugStory](game-299-DebugStory.md) | Client to server |
| 300 | [SendItemListNet](game-300-SendItemListNet.md) | Both |
| 302 | [SyncEntityResource](game-302-SyncEntityResource.md) | Server to client |
| 303 | [ExtraInfo](game-303-ExtraInfo.md) | Server to client |

## RakNet messages

IDs are hexadecimal. Offline messages start at UDP offset zero. Connected
IDs appear inside records. In the direct IPv4 profile, an endpoint is `04`,
four bitwise-complemented IPv4 octets and a BE u16 UDP port. GUIDs are
opaque eight-byte values.

The offline marker `M` is exactly `00 ff ff 00 fe fe fe fe fd fd fd fd 12 34 56 78`.

| ID | Packet | Direction | Purpose |
| --- | --- | --- | --- |
| `0x00` | [Connected ping](raknet-00-ConnectedPing.md) | Both directions | Probe a connected peer and supply a token for the round trip. |
| `0x01` | [Unconnected ping](raknet-01-UnconnectedPing.md) | Client → server | Probe a server without starting a connected session. |
| `0x03` | [Connected pong](raknet-03-ConnectedPong.md) | Both directions | Return the connected ping token and a reading from the responding peer. |
| `0x05` | [Open connection request 1](raknet-05-OpenConnectionRequest1.md) | Client → server | Probe an IPv4 path size and advertise the RakNet protocol byte. |
| `0x06` | [Open connection reply 1](raknet-06-OpenConnectionReply1.md) | Server → client | Offer the server identifier and MTU for the second probe. |
| `0x07` | [Open connection request 2](raknet-07-OpenConnectionRequest2.md) | Client → server | Confirm the target endpoint and MTU and supply the client GUID. |
| `0x08` | [Open connection reply 2](raknet-08-OpenConnectionReply2.md) | Server → client | Confirm the observed client endpoint and finish offline negotiation. |
| `0x09` | [Connection request](raknet-09-ConnectionRequest.md) | Client → server | Request connected transport admission and supply any transport password. |
| `0x10` | [Connection accepted](raknet-10-ConnectionAccepted.md) | Server → client | Assign a transport index and confirm acceptance of the connection request. |
| `0x11` | [Connection failed](raknet-11-ConnectionFailed.md) | Server → client | Signal a failed connection attempt to the native client. |
| `0x12` | [Already connected](raknet-12-AlreadyConnected.md) | Server → client | Reject reuse of an already connected client GUID. |
| `0x13` | [New incoming connection](raknet-13-NewIncomingConnection.md) | Client → server | Confirm transport acceptance by returning the server time token. |
| `0x14` | [Server full](raknet-14-ServerFull.md) | Server → client | Refuse a new transport when the server has no free peer slots. |
| `0x15` | [Disconnect](raknet-15-Disconnect.md) | Both directions | Close a transport explicitly on client exit or server kick. |
| `0x17` | [Banned](raknet-17-Banned.md) | Server → client | Report a transport ban to the native client. |
| `0x18` | [Invalid password](raknet-18-InvalidPassword.md) | Server → client | Reject an incorrect transport password before game login. |
| `0x19` | [Incompatible protocol](raknet-19-IncompatibleProtocol.md) | Server → client | Reject a probe using an incompatible RakNet protocol version. |
| `0x1c` | [Unconnected pong](raknet-1c-UnconnectedPong.md) | Server → client | Correlate an offline probe with the responding server. |
| `0x1f` | [Remote disconnection](raknet-1f-RemoteDisconnection.md) | Native to Java | Read the remote peer index from a local notification. |
| `0x20` | [Remote connection lost](raknet-20-RemoteConnectionLost.md) | Native to Java | Read the remote peer index from a local notification. |
| `0x21` | [Remote incoming connection](raknet-21-RemoteNewIncomingConnection.md) | Native to Java | Read the remote peer index from a local notification. |
| `0x2c` | [Voice request](raknet-2c-VoiceRequest.md) | Client → server | Request a voice channel during connection setup. |
| `0x2d` | [Voice reply](raknet-2d-VoiceReply.md) | Server → client | Return the server’s voice channel settings to the requesting peer. |
| `0x2e` | [Voice channel close](raknet-2e-VoiceChannelClose.md) | Client → server | Close the voice channel while keeping the transport connected. |

## Framing

[Data](raknet-Data.md) carries records. [ACK](raknet-ACK.md) and
[NACK](raknet-NACK.md) report delivery. These outer datagrams do not count
as message IDs. The game marker `86` introduces a separate ID space.

## Message coverage

The README counts distinct offline and connected message IDs in hex.
The [two joins](#connection-timeline) account for `00 01 03 05 06 07 08 09 10 13 15 1c 2c 2d`.
The [transport experiments](#reference-experiments) add
`12 14 18 19` and client-tested refusals `11 17`. The [multi-peer
experiment](#multi-peer-transport-and-voice) adds `2e`. All 21 have codecs.

**UNVERIFIED** — The Build 42.23.0 Java binding in `RakNetPeerInterface`
also names `1f 20 21` for remote disconnection, remote connection loss and
a new remote connection. The [binding prefix](raknet-1f-RemoteDisconnection.md)
can be read and written in an offline diagnostic buffer without interpreting
its suffix. Only [remote loss](raknet-20-RemoteConnectionLost.md) queues a
client failure. Neither disconnection nor [remote arrival](raknet-21-RemoteNewIncomingConnection.md)
changes the binding's connection table. No wire layout for those three is established
by these runs. The chart gives their offline prefix tests a blue outline
and excludes the observed
local event `16`. The binding does not enumerate every native message,
so the total number of RakNet packet types remains unknown.

The [session tests](../../../crates/net/tests/session.rs) verify that a
diagnostic prefix cannot be sent as a control or injected alongside a
game message. To establish a network layout, correlate a native log entry
with complete reassembled records from the same reference session. Keep
the sender, ordering mode and boundaries separate from the local peer index.
The [accepted connection](raknet-10-ConnectionAccepted.md) illustrates
the distinction. The IPv4 family byte on the wire is 4 even for connection
index 0. A single-byte disconnect on the network also has no space for
the peer index consumed by Java.

The `11` and `17` fixtures are synthetic inputs accepted by the stock client.
Their emission by the official server remains **UNVERIFIED**. The coverage
collector includes both in the RakNet count.

## Evidence and units

Two later loopback recordings on 2026-12-22 cover concurrent clients.
M records admission and departure on the stock server. N records a
reconnect and both directions of the movement relay. The
[fixture table](../../../crates/protocol/tests/fixtures/README.md#two-simultaneous-survivors)
lists the source frames and sanitization for each message.

The official client and server completed two IPv4 loopback joins in
`-nosteam` mode on 2026-12-21. The codec and the in-memory server session
cover the observed transport subset. No Ruzoid server participated in these runs.

| Label | Private run under `captures/nosteam/runs/` | Profile | UDP frames | C → S | S → C | UDP payload bytes |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| A | `20261221-220959-363-join` | New character | 1,678 | 518 | 1,160 | 824,635 |
| B | `20261221-221633-566-join` | Same character after restart | 930 | 257 | 673 | 533,153 |

Both `dumpcap.log` files report zero capture drops. All captured lengths equal
their original frame lengths. This does not measure packet loss on other networks.
Each run has `traffic.pcapng`, `client/` and `server/` logs. The corresponding
`*_connections.txt` logs give the event times below. See [version evidence](../VERSION.md).

Frame numbers start at one in each PCAPNG. Offsets start at zero in the UDP
payload. Ranges include both ends. Wire bytes and RakNet IDs are hexadecimal.
Sizes, counts and offsets are decimal. The `udp.length` field in `timing.tsv`
includes the eight-byte UDP header. All payload lengths here exclude it.
Times in the next table are milliseconds since each run's `05` datagram.
BE and LE mean big-endian and little-endian.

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
| `0064` TimeSync | 689 | 693 | 580 | 582 |
| `00d1` SyncPerks | 689 | — | 580 | — |
| `0006` [PlayerConnect](game-006-PlayerConnect.md) | 689 | — | 580 | — |
| `00d2` SyncEquippedRadioFreq | 689 | — | 580 | — |
| `010d`, `010e`, `0113`, `0115` [Server channel setup](game-269-InitPlayerChat.md) | — | 696 | — | 586 |
| `0007` [ConnectedPlayer](game-007-ConnectedPlayer.md) | — | 697 | — | 586 |
| `00bf` [ClimateManagerPacket](game-191-ClimateManagerPacket.md) | — | 698, 1277 | — | 588, 784 |
| `000d` [PlayerUpdateReliable](game-013-PlayerUpdateReliable.md) | 710–1667 | — | 611–901 | — |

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

## Reference experiments

On IPv4 loopback the installed no-Steam Java binding drove the native library
as client and server. A local UDP peer varied delivery, capacity, MTU and
test-only credentials. No game login was involved. Numbers below are hex
for bytes and decimal for counters. See also [the two joins](#evidence-and-units).
The fixtures in `crates/protocol/tests/fixtures` replace GUIDs, endpoints,
clock values and secrets. Synthetic message bodies use `86 00 2a` and a
position byte. That prefix implies no game semantics.

See [delivery under loss](raknet-Data.md#reference-experiments),
[MTU probes](raknet-05-OpenConnectionRequest1.md), [password checks](raknet-09-ConnectionRequest.md) and
[refusal fixtures](../../../crates/protocol/tests/fixtures/README.md#native-loopback-fixtures).

### Multi-peer transport and voice

On 2026-12-22 two headless IPv4 loopback experiments used the stock
42.23.0 client and server native modules with Steam disabled. Each client
had a separate local UDP relay. The relays inspected complete records
before delivery. Java events were recorded independently. Neither game
Login nor audio capture was involved.

See [transport index allocation](raknet-10-ConnectionAccepted.md), [disabled voice settings](raknet-2d-VoiceReply.md)
and [channel closure](raknet-2e-VoiceChannelClose.md) for the individual observations.

In both experiments one client disconnected with `15` and another lost
all traffic while a third stayed connected. The isolated endpoints
reported local event `16`. Neither the relayed UDP messages nor the
Java events included `1f`, `20` or `21`. The same IDs were absent from
the two original joins and the earlier 236 lab samples. The event names
in `RakNetPeerInterface` and handlers in `UdpEngine` alone cannot establish
a packet layout.

The same four stock network peers then connected directly to the Rust
release server on loopback. Each opened and closed the voice channel
twice and observed two disabled-voice replies without losing the
transport. The second peer disconnected and rejoined. Ruzoid logged
five connected transports and five releases without warnings or errors.
No graphical client or audio stream was involved. The separate
[capacity checks](../../SERVER.md#loopback-checks-on-2026-12-22) used
synthetic clients.

## Reproduction

Use the private [capture directories](../CAPTURE.md). For each run check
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
The [subsequent Login experiment](game-001-Login.md) covered the game response up to
the first profile lookup. Later checks exercised [password admission](game-001-Login.md)
and [both profile paths](game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
through the client sending `PlayerConnect`. A RakNet acknowledgment of
[ConnectedPlayer](game-007-ConnectedPlayer.md) proves delivery of that record. Evidence
of interactive gameplay must come from the client itself.
