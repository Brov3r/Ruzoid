# Autonomous single-client check, 2026-12-26

This is a compatibility check on Windows with one unmodified
[42.23.0 client](VERSION.md), no Steam transport and a loopback Ruzoid
test world. No official server, server resources or second client were
used. The first entry used isolated profile data. Later runs opened the
ordinary client menu and selected the same saved non-administrative
account. A different reset ID invalidated the client's existing local
multiplayer cache on the first switch. Subsequent restarts kept the
world ID. Use a disposable favorite and a backed-up profile for repeat
tests.

## Standalone package

The final Windows check used a private loopback port and a separate
directory. A second release build used the locked Cargo dependencies
offline with just the workspace manifests, crates, project assets,
license and example settings. Neither build required an installed
game or access to the reference server. The game client was not used
to validate the final routing changes.

* The ZIP (6,046,525 bytes) contained just `Ruzoid.exe` (10,534,912 bytes)
  inside its release directory.
  `--version` identified 42.23.0 and `--license` matched the project license.
* Startup recovered all 92,399 entries across 99 groups. The independent
  reader compared the dictionary's 5,093 items, 219 entities, erosion
  entries and script versions against the database. The 121,565 bytes
  of dictionary data remained identical across both builds.
* A damaged cache was regenerated. A truncated dictionary in a separate
  test database prevented UDP startup without rewriting the bad binding.
* A read-only backup from before the drive preserved its character, seven
  inventory records, 16 containers with 14 stored items, three floor
  drops, one broken window, faction data and clock. After a second
  restart with four explicit [wreck profiles](../VEHICLES.md#static-wrecks),
  two [door states](packets/game-215-ChunkObjectStateResponse.md#door-snapshots)
  and one [radio calibration](packets/game-295-RadioDeviceDataState.md#stationary-receivers-on-battery-power)
  added to the disposable copy, the three types of rows loaded.
  The first launch installed a [sedan](../VEHICLES.md#operating-sedan)
  on the Muldraugh road. The restart retained its vehicle and component
  IDs, adjusted coordinates and charge, and all previously compared tables.
  SQLite integrity and foreign-key checks passed.
* Both release builds then reopened a separate copy of the post-drive
  save. The character, sedan pose and charge, world state, dictionary,
  storage, trade history, floor drops, doors and broken window were
  unchanged. The new cargo and indexed door tables started empty.
* A synthetic UDP probe exercised the packaged executable in another
  private directory. After the transport handshake, [116](packets/game-116-Ping.md)
  echoed the test label and returned one connection including the probe
  and a limit of 32. The database had no account, character or visit
  rows after disconnect. A real client browser was not used for this check.

The [exchange checks](../../crates/server/tests/unit/udp/replication/services/exchange.rs)
use two in-process sessions and temporary SQLite state. They verify log
fields, a unique history row, rollback of both inventories, stale
generations, private departure feedback and cancellation. The
[seat conflict checks](../../crates/server/tests/unit/udp/replication/services/vehicles.rs)
also use simulated participants. Neither exercise validates the corresponding
windows on two running stock clients.

## Vehicle and map replay

The [sedan tests](../../crates/server/tests/unit/udp/replication/services/sedan.rs)
use local generations. They cover rear entry, driver change, ignition,
time-ordered movement, owner exclusion, exit, passenger map forwarding,
sound range and cancellation. The [persistence tests](../../crates/server/tests/unit/vehicles/sedan.rs)
cover component reservations, parking conflicts, battery and pose.
The driving reports use adjusted server time and positions. Synthetic
passenger and sound traffic receives no captured test credit.
The [server grid](packets/game-039-ServerMap.md#live-grid-updates) and
[shared textures](packets/game-119-WorldMap.md#public-texture-records)
also require live client checks.

### Stock client road session

The first run entered the saved world at 16:05:55. A single client
confirmed the parked car. A later connection validated passenger door
actions, inside placement, a seat switch, manual ignition and shutdown.
The client requested a 15-chunk view. Without a matching ID 39 it reported
zero ordinary acceleration. The operator used Shift cruise control to
reach about 5.2 km/h and travel three tiles. The working save retained
the new position and battery charge. The unhandled EngineDoor and TrunkDoor
requests from that session are now [regression fixtures](packets/game-122-NetTimedAction.md#body-panel-handling).

After the fix the same client entered at 16:16:58 and received a 26-byte
ID 39 with width 15 and nine loaded flags. A [keyboard start](packets/game-198-ClientCommand.md#vehicle-ignition)
was followed by signed speeds below −19 and above 66 km/h. The server
sent new grids during travel and checkpointed the car and character
near (10930, 10049) and then farther along the route. The packets
show signed motion. They do not prove which keys the operator held.

The stock client sent hood actions 60–62 and trunk actions 63–66.
Each was accepted and completed with an ID 70 update. The later door
lock action 69 stalled until cancellation. The run also exposed
unsupported headlight, horn and heater commands. The attempted deposits
used [vehicle item transfers](packets/game-120-ItemTransaction.md)
with references 82, 96 and 146. All three failed on that live build.
The new code tests the recorded actions and a database restart offline.
Visual panel poses, locking, lighting, heater feedback, actual cargo
refresh and remote interpolation remain **UNVERIFIED** on the new build.

Two different window cases occurred on the drive. The shopfront at
(11687, 8375, 0) has a permanent lock. The pane at (11685, 8389, 0)
follows an air conditioner and needs the later object index. The
expanded index distinguishes them. Live retests are still **UNVERIFIED**.

### Next stock-client checks

Use a disposable world on Ruzoid. Keep the unmodified client on Build
42.23.0. The following cases have **UNVERIFIED** client outcomes.

1. Approach the [road site](../VEHICLES.md#muldraugh-parking-space).
   Expect one CarNormal at (10774.5, 10262.125). Walk away and return.
   Check for duplicate vehicles, missing wheels and door alignment.
2. Open the rear left door, enter and close it. Switch to the driver
   and start from the vehicle menu. In a separate attempt use the pedal.
   Record whether either action prompts for a key or stalls.
3. Drive across X 10808 at width 15 or X 10800 at width 13 on an unobstructed route. Check the transition
   of the map grid, steering and sound at the boundary. Stop, shut
   down and exit. Reconnect and verify the final position, then restart
   the server and verify the parked position and remaining charge.
4. Open and close each right door. Enter each seat through its own
   door and check ordinary exit. Verify an on-foot movement after exit.
5. Share a public texture symbol, change it and reconnect. Verify the
   edited symbol once, remove it and reconnect to check absence. Also
   check a held flashlight after the next ten-minute game clock change.
6. In a later two-client session check a contested seat, synchronized
   passenger movement, area loading, remote engine sound, departure
   during ignition, hidden symbol authors and simultaneous trade.

## Fast local replay

Run `cargo test --offline -p server --bin Ruzoid solo_replay` with
dependencies cached. The [scenario](../../crates/server/tests/unit/udp/replication/items/solo.rs)
uses a disposable in-memory database, the packaged definitions and
sanitized client requests. No game, account, capture tool or listening
socket is needed. It follows one character, a cupboard and a window from
crafting to a durable change of dressing. It verifies the separate reliable
craft history update and the ordered inventory updates before the cupboard
transfer. It binds the recorded actor,
limb and item references to the run's actual outputs. The test owns the
position changes and advances inventory deadlines. The window uses its
real timer. It checks every write and validates the final saved profile.

Use the fast replay during development. Group related checks of menus,
timing and reloads in one live session. Add newly observed variants as
sanitized fixtures with packet notes before extending the scenario.
The replay cannot prove wire delivery, rendering or client pathfinding.

To include the held supply, stale hands and garment replacement cases,
use `cargo test --offline -p server --bin Ruzoid items::tests::solo::`.
The inventory batches have independent transport windows. The replay
joins the fragmented owner damage snapshot and checks the body against
the committed profile. It does not simulate ACK loss.

## Observations

| Action | Result |
| --- | --- |
| Create a character and return | The client initialized its [dictionary](packets/game-043-RequestData.md#local-verification-on-2026-12-26) and entered with the complete 120-part setup. The server recorded new and restored entries. |
| Remove a polo shirt, reconnect, then use Rip Clothing | The shirt was still unequipped. [Crafting](packets/game-122-NetTimedAction.md#ripping-clean-cotton) produced Rag (2). One rag could move to a kitchen cupboard and back. |
| Break a registered pane from outside with both hands empty | The [menu action](packets/game-122-NetTimedAction.md#building-window-request) replaced Smash Window with Remove Broken Glass and Climb Through. Health showed a scratched, bleeding right forearm. SQLite held the pane and a glass landing one tile west. |
| Restart both programs and reconnect | The player was outside at the same window. The changed menu, injury and both rags survived. Walking around the building reached the kitchen. The cupboard retained its bottle opener, spatula and sponge. |
| Put the two rags in the cupboard, then Grab all on the group | Two [transactions](packets/game-120-ItemTransaction.md#two-rags-in-one-transaction) committed the same pair of item IDs in opposite directions. Inventory weight went from 1.19 to 0.99 and back. Cupboard weight went from 0.9 to 1.1 and back. |
| Restart the server after the return | Startup found seven inventory records, eleven existing containers and no newly seeded rows. |
| Apply a clean rag to the right forearm from Health | The client drew a white bandage, displayed Bandaged in green and stopped showing Bleeding. Slight damage remained. Inventory showed one rag and weight 1.09. The saved Doctor experience was 1.25 and SQLite integrity passed. |
| Reconnect to the Windows release build | The right forearm retained the dressing and the inventory contained the other rag. After the entry correction, the client showed 1.09 / 12 immediately. Moving the rag into the cupboard and back preserved the treatment. |
| Remove the dressing and bandage the same arm again | The tester used the restored character. Two independent commits returned one rag and consumed the other. The save contained the returned instance and one dressing. Doctor experience stayed at 1.25 and the SQLite integrity check passed. |

## Additional player actions

The tester stayed on one session. The last observation interval retained
142 selected client messages, including 48 ID 122 requests. Eighteen
were `ISWaitWhileGettingUp` transitions. The observations below also
use the immediately preceding session logs and earlier samples. Repeated
requests and cancellations do not imply successful transactions.

| Action | Observed on the running build | Follow-up |
| --- | --- | --- |
| Equip and release the returned rag | The secondary-hand and release transactions committed. | The [window test](../../crates/server/tests/unit/udp/replication/items/solo.rs) checks the occupied hand and a stale choice. |
| Move three cupboard items to the floor | The same three IDs resolved to a sponge, spatula and bottle opener in the floor table. The character carried none of them. | [Direct transfers](packets/game-120-ItemTransaction.md#direct-transfers-involving-stationary-storage) remain subject to separate authority at both endpoints. |
| Take ankle socks from a dresser and request wear | One new instance entered the profile alongside the previously worn pair. The earlier server did not replace the occupant. | [Same-slot wear](packets/game-122-NetTimedAction.md#replacing-a-worn-garment) now stages both changes. Live delivery remains **UNVERIFIED**. |
| Create a faction | The owner and tag persisted. | Other-player invitations require another client. |
| Shove with an empty primary hand | A [sound](packets/game-177-PlaySound.md), [collision check](packets/game-173-AttackCollisionCheckPacket.md) and [strike](packets/game-152-PlayerHit.md) arrived. | The 94-byte miss can be validated. The 182-byte variant and actual damage remain **UNVERIFIED**. |
| Smash the window over a bed | Three requests and matching cancellations. No new pane or injury appeared in the save. | [One pane without loose glass](packets/game-122-NetTimedAction.md#window-above-a-bed) now has separate storage. Other unsupported map addresses stay closed to edits. |
| Try two more windows | Both requests were cancelled. One identified a pane at object index 3. The final checkpoint was west of the other pane. | [Either-side strikes](packets/game-122-NetTimedAction.md#choosing-the-side-of-a-building-window) now check the same side twice and allow an obstructed destination. Automated tests cover the dresser, bed, competing strikes, a shared landing and reload. The corrected paths still need a live check. |
| Garage and oven settings | The client reported [object state](packets/game-197-SyncIsoObject.md), including two 80-byte and two 27-byte messages. | Offline decoding only. No lock, temperature or timer change was accepted. |
| Toggle a device, window or curtain, remove a sheet, exercise or rest | Requests and cancellations arrived. The actions did not complete on the server. | [Timed requests](packets/game-122-NetTimedAction.md) have separate shape checks and refusal tests. |
| Dig furrows, drink, toggle the stove or light and remove a bulb | The client requested these actions. | Item consumption, water quality, terrain, electric circuits and persistent equipment state still need authoritative simulation. |

## Evidence boundaries

Private action traces were restricted to the already admitted local
client. Frame numbers are local to each trace. Only sanitized application
fixtures enter the tests. The Ruzoid responses are implementation output.
They cannot independently establish a stock server reply.

* Transfer frames 103 and 116 cover one-input crafting and the original
  double deposit. Pairs frames 31 and 75 show the successful retry and return.
* The window request is frame 77 of its own trace. The treatment request is
  frame 16 of another. These initially unsupported requests preceded the
  implementation. On the older build, walking did not resume after the
  unsupported dressing request until reconnect. Causation is **UNVERIFIED**.
  The removal trace then recorded [frame 12](packets/game-122-NetTimedAction.md#removing-a-rag)
  after restoring the dressed arm.
* One client establishes neither concurrent authority nor another player's
  view. An independent cold cache, the indoor glass object, alternate pane
  orientations, general door synchronization, combat and vehicles in
  motion remain **UNVERIFIED**.
