# Vehicle identities and saved components

The [startup loader](../crates/server/src/vehicles.rs) uses the embedded
[Build 42.23.0 catalog](CATALOG.md). It resolves 241 vehicle script names,
56 distinct part names and six distinct passenger names. There are 7,990
model-to-part references and 380 model-to-passenger references. Each
passenger place must have a matching seat part. Empty declarations are
preserved, including scripts with no recorded passenger places. A missing
component does not authorize an operation on it.

The [world index](../crates/world/src/vehicles.rs) stores two 64-bit masks
per model, one per namespace. Each model also keeps its declaration
order as one byte per passenger place. Model names are shared across instances.
Part conditions and passenger identities allocate space only when present.
The loader uses the existing SQLite catalog. No second vehicle data file
is compiled into the executable. Vehicle lookup is a hash lookup by an
ID from 0 through 32,766. The tick need not scan model declarations
or query SQLite.

## Muldraugh parking space

The [offline site scan](../tools/map-discovery.md#indoor-floors-lamps-and-road-sites)
records 482 verified road clearances. On a new reset Ruzoid selects the
closest site within 48 tiles of the first configured unemployed start
in the first region. A missing match or a start above or below ground
leaves the reset without an automatically installed sedan. Saved cars
take precedence over subsequent spawn changes. The four built-in starts
come from [project defaults](../crates/world/data/spawns.tsv). An
operator can override them with `[[spawn]]` in the server configuration.

With the defaults the selected center (10774.5, 10262.125, 0) faces west. The unit XYZW
rotation is (0, −1/√2, 0, 1/√2), placing the driver on the south side,
toward the starting house. A read-only check of the Build 42.23.0 client's
`Muldraugh, KY` cell 42,40 lot header and lot pack against its tile
definitions covered all 36 ground squares at X 10770–10778 and Y 10260–10263
inclusive. Each base layer is an exterior `Road_07` diamond solid floor.
The middle two rows contain only the road. Each outer square additionally
has a floor-attached overlay with no collision or placement obstruction.
The fence at Y 10259 lies outside the checked rectangle.

The [CarNormal footprint and door areas](protocol/packets/game-081-VehicleEnter.md#carnormal-geometry)
fit entirely on those squares. The [geometry tests](../crates/world/tests/unit/vehicles/geometry.rs)
check the orientation, body corners, approaches, exits and bounds against
this rectangle without reading the game. The check establishes base-map
clearance only. Another vehicle, moving player or later world edit may
occupy the site. The [single-client run](protocol/SOLO.md#stock-client-road-session) confirmed this placement. Dynamic collision remains **UNVERIFIED**.

## Operating sedan

The [startup transaction](../crates/server/src/vehicles/sedan.rs) checks
the road site above. A reset without a previous installation receives
one `Base.CarNormal` when a site matches and no ground-level vehicle occupies the
seven-tile clearance on both axes. The machine is an original server
placement. Its generated [full record](protocol/packets/game-069-VehicleFullUpdate.md)
uses this world's item dictionary and reserves 41 consecutive item
instances, one for each component slot. There are 37 installed items,
four seats, four passenger doors and no radio device. The ignition is
hotwired so the driver needs no generated key. The car starts parked,
with a full tank and a charged battery.

The [tick](../crates/server/src/udp/replication/services/sedan.rs)
publishes the full car on approach. It validates proximity, an unobstructed
approach and timed actions for each passenger door. Entry requires a
[clear route to a free seat](protocol/packets/game-081-VehicleEnter.md#exterior-approach)
and an open door on a stopped car. A passenger may complete inside placement
and switch to another free seat. Exits and disconnects release ownership.
Pending on-foot movement and loose-glass contact cannot move or damage
a seated passenger. While seated, positions come from the approved pose.

A driver can use a [timed start or manual shutdown](protocol/packets/game-122-NetTimedAction.md)
or the [keyboard start](protocol/packets/game-198-ClientCommand.md#vehicle-ignition).
An accepted start subtracts 0.025 of full charge once. A healthy start
grants [physics ownership](protocol/packets/game-071-VehiclePhysicsReliable.md#driver-validation)
on Running. Manual shutdown retains an existing driver's grant.
Both delivery modes share one ordered time history. The server bounds
elapsed travel, rotation, speed, height and wheel values. It checks
[ground collisions](#ground-collision-checks) before updating
positions, visibility and observers. Passengers report chunk availability
privately to the current driver. The engine is [audible](protocol/packets/game-084-VehicleSoundAddVehicle.md)
within 200 tiles on each axis. A visual introduction is independent of audio.

The [map grid](protocol/packets/game-039-ServerMap.md#live-grid-updates)
advertises scanned base coverage. Membership in that grid does not
constitute collision geometry. The server has no independent tire or
terrain simulation. [Collision requests](protocol/packets/game-077-VehicleCollide.md#stationary-wrecks)
for visible stationary wrecks restore server authority privately.
Trailer links, repairs, damage, fuel use, battery
recharging and engine failures remain outside the operating profile.
A sufficiently discharged vehicle cannot start again through this path.

### Cargo, lights and body panels

The server now handles single-item inventory transfers to and from
the trunk, glove box and four seat slots via [120](protocol/packets/game-120-ItemTransaction.md).
The transaction binds the actual installed car and part to the primary
character. Acknowledgment follows the database result. Full updates
restore contents after a reconnect. Moving into an occupied seat is
restricted by its contents. Other transfer shapes, weight modifiers
and live post-change inventory refresh remain **UNVERIFIED**.

The driver can request brake lights, headlights, the horn and heater.
[Vehicle updates](protocol/packets/game-070-VehicleUpdate.md) project
accepted state. A running engine is required to heat the cabin. This
does not simulate temperature, electrical load or fuel consumption.
Turning an engine off clears the heater. Departure releases the horn
and brakes. Headlights persist in memory until switched off or restarted.

The unmodified client reported two hood openings and a close and two
trunk open/close sequences. Ruzoid completed the timed actions and
sent part changes. A door's logical state is independent of the model's
visible pose. The client starts a character action and sound in
`ISOpenVehicleDoor.start`. `BaseVehicle.playPartAnim` needs the
corresponding part model and clip. No independent panel clip was
verified for stock `CarNormal`. A visible change of pose on this model
remains **UNVERIFIED**. No invented animation packet is sent.

An [obstructed exit](protocol/packets/game-082-VehicleExit.md#obstructed-exit)
still releases the seat. A checked alternate projection is local server
policy. If no exit is clear, the actor remains at the inside position and
may need to board again or wait until the obstruction is cleared.

## Ground collision checks

Ruzoid uses horizontal model extents in tiles. See Build 42.23.0
`VehicleScript.Loaded`, `VehiclePoly.init` and `BaseVehicle.getPoly`.
The five supported ground profiles share a scale of 1.82 and zero
horizontal center-of-mass offset. The initial axes come from the saved
rotation. Accepted driver samples replace both center and yaw.

| Model | Half-width | Half-length |
| --- | ---: | ---: |
| CarNormal | 0.809991 | 2.370004 |
| SUVBurnt | 0.820001 | 1.989988 |
| PickUpVanBurnt | 0.740012 | 1.989988 |
| PickupSpecialBurnt | 0.730002 | 1.989988 |
| CarNormalBurnt | 0.730002 | 2.370004 |

On foot, a segment must stay outside the oriented footprint of the
live sedan and restored wrecks. `CollideWithObstaclesPoly` uses
`BaseVehicle.getPolyPlusRadius`. The two horizontal half-extents
increase by 0.15 tile except in a room whose name contains
`garagestorage`, where both decrease by 0.15. An unresolved room
uses the smaller bound. Touching a side without crossing it is legal.
A character already inside can move out toward a nearest side.
The ground rectangle does not obstruct movement on higher floors.

For [driver reports](protocol/packets/game-071-VehiclePhysicsReliable.md#swept-ground-checks)
the body has no walking margin. The server checks linear translation
and the shorter rotation between accepted and proposed headings. The
separating-axis test clips the full translation interval for a fixed
heading. Turns use bounded subdivision with inner and outer rectangles.
Only confirmed overlap blocks movement. The check covers nearby wrecks,
solid cells, live furniture, and individual west and north barriers,
including static fences and window frames. Tree trunks use the center
of the tile. A body already intersecting an obstacle after a restart
or a door closure can translate along or away from its nearest separating
axis without turning. Only the last accepted pose is published. A blocked
sample causes no new reply, so the driver's local prediction can diverge.
The ground-only policy also requires a known floor without water or
stairs. These restrictions approximate terrain for Ruzoid. They do
not reproduce suspension, tire forces or a native physics engine.

**UNVERIFIED** — near-tangent contacts during rotation, detailed tree
and mesh shapes, dynamic replacement of a garage room, vehicle roll,
ramming, towing, crash damage and the response of the stock client to
a refused trajectory.

## Persistence

A blocking worker reads one SQLite transaction before admission. Each
table is scoped by the current world reset.

Build 42.23.0 [`VehicleIDMap.resize` and `VehicleIDMap.put`](protocol/packets/game-069-VehicleFullUpdate.md#client-binding)
cap the client map at 32,767 entries and require each ID to be strictly
below its capacity. New tables enforce this bound. The world also checks
each ID on restore because older SQLite tables allowed 32,767. Such an
entry prevents loading its reset and remains unchanged on disk.

| Table | Trusted state | Invariant |
| --- | --- | --- |
| `vehicle_instances` | ID, exact short model name and XYZ tile position | Unique ID per reset, finite in-world coordinates, no towing link |
| `vehicle_conditions` | Instance, declared part name and integer condition | One value from 0 through 100 per declared part |
| `vehicle_seats` | Instance, declared passenger name and primary character | Each seat and each character appears at most once per reset |
| `vehicle_wrecks` | Instance, orientation, paint and identifiers | One explicit static wreck per supported ground-level instance |
| `vehicle_cargo` | Reset, installed vehicle, part, item ID and inventory record | Each item has one owner and a valid storage slot |
| `road_sedans` | Vehicle ID, first component ID, XY position, unit ground heading and battery fraction | One installed CarNormal per reset, distinct from all other vehicles and saved items |

The world validates component membership even when foreign key enforcement
was disabled during an earlier write. Unknown scripts, invalid links,
missing component owners and stale characters prevent admission. Restoration
does not repair vehicle state. The [startup tests](../crates/server/tests/unit/vehicles.rs)
exercise independent resets, corrupt records and real declaration names.

No player action runs during restoration, so there is no gameplay decision.
The generic fleet is empty without saved instances. Only the server
can install a new sedan during startup. A character's saved seat does not grant
driving authority.

## Static wrecks

Only four [observed profiles](protocol/packets/game-069-VehicleFullUpdate.md#parked-wrecks)
can carry an explicit `vehicle_wrecks` row. `SUVBurnt` and `CarNormalBurnt`
use skin 0 facing west. `PickupSpecialBurnt` uses skin 2 facing west.
`PickUpVanBurnt` uses skin 0 facing north. Each must declare zero parts
and zero passenger places. Skin, direction and the observed history flags
belong to the profile. A matching name alone leaves an ordinary instance
outside the wreck index.

| Columns | Meaning and restore checks |
| --- | --- |
| `reset_id`, `vehicle_id` | Primary key and reference to an existing instance in the same reset |
| `qy`, `qw` | Components of the rotation quaternion (0, qy, 0, qw), each in [−1, 1]. Squared length must differ from one by at most 0.00001 |
| `hue`, `saturation`, `value` | Finite HSV components in [0, 1] |
| `key_id`, `mechanical_id` | Nonnegative signed 32-bit integers |

The position comes from `vehicle_instances`. Z must be zero. X and Y
retain their tile fractions for visibility and chunk lookup. The client
clamps each saved fraction to 0.0005 through 0.9995. The loader never
rewrites coordinates or normalizes an invalid rotation.

The startup transaction builds two sparse indexes, one by vehicle ID
and one by the 8 × 8 tile chunk containing the position. They allocate
no entries in worlds without explicit wrecks. A chunk lookup visits only
its own IDs. Loading an existing database creates the empty table without
promoting any old row. An invalid or orphaned row fails the reset load.

## Wire boundaries

The tick handles [68](protocol/packets/game-068-VehicleRequest.md)
for an admitted player. Only an existing vehicle outside the requested
view gets a private [76](protocol/packets/game-076-VehicleRemove.md).
The check never deletes a database row. A request cannot create a
vehicle or grant control. An ordinary saved instance without an explicit
wreck row supplies no full update.

The tick schedules [full updates](protocol/packets/game-069-VehicleFullUpdate.md)
on entry, on approach and in response to a nearby full request. Each
generation coalesces at most 512 pending IDs and sends up to four per
tick after another range check. The seven-byte [towing state](protocol/packets/game-075-VehicleTowingState.md)
is sent once at entry even if there are vehicles. Saved tow links are unsupported.

## Seat conflicts

For separately saved fleet members, the tick resolves [entry](protocol/packets/game-081-VehicleEnter.md#occupied-seats)
and [switch](protocol/packets/game-083-VehicleSwitchSeat.md#contested-destination)
reports through the saved vehicle's own passenger order. The shared seat
dictionary has no wire ordering. A different active occupant can trigger
a private exit correction or a reversed switch. The server requires both
characters to be on the vehicle floor, in its view and mutually visible.
Switch corrections also require the sender to own the original seat.
These messages never displace a passenger, publish a populated model or
grant physics authority. A fresh world has no registered occupants.

## Driving session

The 2026-12-26 Build 42.23.0 reference runs were separate from the
[Ruzoid survivor checks](protocol/SOLO.md). A single stock client joined
the user's local no-Steam session. Collection began after admission.
Frame numbers start over for each observation. The runtime has no access
to the reference process, its installation, its saves or the captures.

The first run included 49 complete ID 69 updates across 18 scripts.
Ten scripts had parts. There were three entries, three exits and a seat
switch. [Passenger position](protocol/packets/game-078-VehiclePassengerPosition.md)
and [seat transitions](protocol/packets/game-081-VehicleEnter.md) have
captured tests. Door actions use [122](protocol/packets/game-122-NetTimedAction.md).
The tick accepts supported passenger doors on the operating sedan. It privately refuses unsupported verified forms without changing a vehicle.

The drive included 73 reliable and 2,295 unreliable physics reports,
46 collision-state requests, five trailer attachments and four
detachments. These are message counts, not counts of distinct impacts.
The recorder retained the first 40 of 88 full updates and the first
1,350 of 2,040 incremental updates. Each of the 49 original and 40 later
full examples round-tripped byte for byte. All 22 observed populated
models agreed with the catalog's part order. Internal mask positions
are independent of these serialized ordinals.

The [motion codec](../crates/protocol/src/vehicles/motion.rs) accepts
four-wheel client samples and the [zero-wheel form](protocol/packets/game-072-VehiclePhysicsUnreliable.md#zero-wheels).
An independent binary field check consumed and rebuilt all 2,368
motion envelopes. There were 2,356 four-wheel and 12 zero-wheel reports.
Times increased independently for each of four vehicles. Vehicle 222
had 1,729 samples spanning 299,330 ms and signed speeds from −12.8
through 58.2 km/h. These are sample ranges, never gameplay limits.
[Engine, ignition, part and authority updates](protocol/packets/game-070-VehicleUpdate.md#driving-session)
are checked offline. Ruzoid generates its installed car from typed parameters and the local registry. **UNVERIFIED** on Ruzoid are visual
confirmation of the four parked profiles, populated vehicle publication,
occupant changes, key use, motion authority, collision response, towing,
remote interpolation and recovery of an active vehicle after reconnect.
