# VehicleFullUpdate

[Packet index](README.md#two-player-observations) · Game ID 69 · `86 00 45` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 3 | 9564 | 1 | RO-0 | 584 | 7755 |
| N | Server | 2 | 8733–9564 | 2 | RO-0 | 6021 | 46344 |

Reference: `PacketTypes.PacketType.VehicleFullUpdate` and `VehicleFullUpdatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Initialize a client vehicle. VehiclePacket carries a vehicle ID and position. The full form adds a serialized vehicle, authorization, orientation and passengers. The receiver builds the vehicle and its associations.

See [Populated car](#populated-car) for the observed component framing. Occupied
seats and item subtype payloads remain **UNVERIFIED**.

## Reference layout

The server sends a complete vehicle to a relevant client. The receiver creates or
refreshes the vehicle and applies authorization, interpolation and passenger state.

An i16 vehicle ID and f32 XYZ position precede the update. The reference subset requires
a serialized vehicle (boolean true, class byte 33), f32 offsets XY and XYZ, i32
direction, optional version-253 table, f32 height and rotation XYZW, UTF script, i32
skin and engine-running boolean. Seven i32 fields give initial and current front/rear
durability, engine loudness and quality, and key ID. The next fields are a key-spawn
byte, four booleans for headlights, creation, horn and reversing sound, and two lightbar
mode bytes. An i16 count precedes parts, limited here to 256. Each supported part has
UTF ID, created boolean, f32 update time, seven optional fields (item, container,
table, device, light, door and window) marked by booleans, i32 condition, f32
friction, i32 installer skill, f32 suspension compression and damping and a false
entity extension flag. Door
data is three booleans for open, locked and broken. Window data is byte condition and
open boolean.

After parts come four key and hotwire booleans, f32 rust and HSV, i32 engine power, i16
vehicle ID, i32 mechanical ID, alarm boolean, f64 alarm time, UTF alarm sound, f64 siren
time and a boolean followed by the current key item if present. An i8 blood count precedes UTF region and byte intensity
pairs. Towing presence optionally adds i32 towed ID, two UTF attachment names and f32 Z
offset. An i32 towing parent, f32 regulator speed and three history booleans precede a
one-byte empty animal block with i32 size. Authorization is i32 mode and i16 player.
Interpolation carries an i16 byte size, i64 time, twelve f32 values for XYZ, quaternion
XYZW, velocity XYZ, engine speed and throttle, an i16 wheel count (up to four here),
then four f32 values per wheel for steering, rotation, skid and suspension length. A
final byte 255 is outside the size. The script defines the implicit seat count.
The layouts of the 8–10 KiB vehicles in M and N remain **UNVERIFIED**.

Build 42.23.0 sources include `PacketTypes.PacketType.VehicleFullUpdate` and
`VehicleFullUpdatePacket`, with VehiclePacket, BaseVehicle.save, IsoMovingObject.save,
IsoObject.factoryVehicle, VehiclePart.save, VehicleAuthorization,
VehicleInterpolationData and VehiclePassengers. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.

## Client binding

`VehiclePacket.set/parse` sends world X and Y in tiles. The third float
is the physics transform's vertical coordinate. The client looks up a
loaded grid square at floor zero. A local saved floor alone cannot supply
this height. `VehicleIDMap.put/resize` grows to at most 32,767 entries.
The admissible indices are 0 through 32,766.

On the first full update for a loaded square, `VehicleFullUpdatePacket.parse`
loads version 253, adds the instance to the chunk and registers the ID.
For an already known ID it loads a temporary instance to refresh the
transform. A second full update cannot be assumed to replace a faulty
initial set of parts. `VehicleParts.setScript` associates loaded parts by
name, then rebuilds their order using the model script. Subsequent
[component updates](game-070-VehicleUpdate.md) use runtime ordinals.

`VehicleAuthorization` writes the `BaseVehicle.Authorization` ordinal
(0 Server, 1 LocalCollide, 2 RemoteCollide, 3 Local, 4 Remote) followed
by the player ID. `VehicleInterpolationData.set/write` uses the runtime
wheel array. Its length contributes 16 bytes per wheel to a 58-byte
fixed payload. Four wheels give a length of 122 before the separate
255 marker. The sender does not count wheel declarations in the catalog.

`BaseVehicle.setScript/getMaxPassengers` uses the number of passenger
declarations. `VehiclePassengers.write/parse` follows the marker with
exactly one signed i16 per passenger place in script order, without a
count prefix. Each empty place is −1. A four-place car with no occupants
still has eight bytes here. For an unknown nonnegative player the client
requests [15](game-015-PlayerDataRequest.md). The reference codec checks
empty places for the scripts below. Occupants and their seat order remain
**UNVERIFIED** on the wire.

## Parked wrecks

The local 42.23.0 observation after admission in frame 5532 contained
two complete reliable ordered updates on channel 0. Both are on floor
zero and face west (`IsoDirections.W` ordinal 2). The fields below are
common except where noted. Offsets include the game envelope.

| Offset for SUV | Contents and units |
| ---: | --- |
| 3 | i16 ID and f32 X, Y, physics height 0.1 |
| 17 | Serialize flag 1, factory 33, rendering offsets 64 and 192, tile X, Y, floor 0, direction 2, no table |
| 44 | Physics height 0.1 and rotation quaternion (0, Y, 0, W) |
| 64 | UTF `Base.SUVBurnt` with skin 0 or `Base.PickupSpecialBurnt` with skin 2. Add ten to subsequent offsets for the latter. |
| 83 | Engine off, four durability values 100, zero engine loudness and quality, i32 key ID |
| 112 | Key-spawn byte 0, lamps off, created, no horn or reverse signal, both lightbar modes 0, no parts |
| 121 | No keys or hotwire flags, rust 1, f32 hue, saturation and value, zero engine power |
| 145 | Repeated vehicle ID, i32 mechanical ID, alarm off, zero start times and empty alarm sound |
| 170 | No current key, blood or tow attachment. Parent −1, regulator 0, three false history flags and a one-byte empty extension |
| 189 | Server authority, player −1, framed 122-byte interpolation payload, marker 255, no passenger slots |

`IsoMovingObject.save` writes the forward direction separately. The
heading in the two samples is independent of the exact rotation. In
`BaseVehicle.save` only the moving-object copy of X and Y is clamped
inside its tile by 0.0005. The interpolation block repeats position,
height and quaternion with zero time, velocity, motor speed, throttle
and four sets of zero wheel values. See the [encoder test](../../../crates/protocol/tests/vehicle_wrecks.rs).
Both model/skin pairs have zero declared parts and passenger places.

### Additional parked variants

The Build 42.23.0 run `vehicle-trip-131558` included two more stationary
wrecks in the first 40 full updates. Both were 326 bytes. Their script
names are six bytes longer than the SUV name. The first field following
the name is the i32 skin at offset 85. Other offsets after the name
increase by six in the table above.

| Frame | Script | Skin | Direction at 39 | Rust at 131 | History at 187–189 |
| ---: | --- | ---: | --- | ---: | --- |
| 5674 | `Base.PickUpVanBurnt` | 0 | 0 North | 1 | 0, 1, 0 |
| 5842 | `Base.CarNormalBurnt` | 0 | 2 West | 0 | 0, 1, 0 |

`IsoDirections` supplies the direction ordinals. `BaseVehicle.save`
writes previously entered, previously moved and attempted key drop in
that order. Both records have a movement history flag despite zero
velocity. The outer and interpolated positions are integral tiles.
The saved copy alone has the 0.0005 lower clamp, rounded to f32.
The [sanitized samples](../../../crates/protocol/tests/vehicle_wrecks.rs)
replace the vehicle, key and mechanical IDs and all position copies,
preserving this distinction. Neither script declares parts or passenger
places. These direction, rust and history values describe the specific
variants observed. Other combinations remain **UNVERIFIED**.

### Publication

Ruzoid publishes these stationary records from its own validated
database to admitted nearby viewers on entry and approach. An explicit
in-range [full request](game-068-VehicleRequest.md#multiple-visible-vehicles)
can refresh the projection. No client can create or mutate an instance.
An ordinary saved vehicle without these fields has no such projection.
Delivery to a live client from Ruzoid, physical collision, other skins,
other facings and moving these objects remain **UNVERIFIED**.

## Local state

The [local vehicle index](../../VEHICLES.md) resolves script names,
declared passenger places and parts by name. These declarations do not
give the runtime ordinals or populated item records a full update needs.
The existing local Ruzoid V and W captures contain no vehicle packets
in the range 68–86. Their absence cannot establish an empty passenger
tail or an empty component list. The four parked variants and the
[CarNormal projection](#stationary-carnormal) use distinct encoders.

## Populated car

The Build 42.23.0 server sent a 5,295-byte `Base.CarNormal` full update to
one client. The [sanitized fixture](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
retains the original record boundaries. Offsets below start at the game marker.
The script UTF starts at 64. The i16 count at 120 precedes 41 records in
[122, 5075). All part IDs matched the [catalog](../../CATALOG.md) in order,
including the four seats. Six container types repeat part names inside the
records, so looking for the next name cannot establish a boundary.

Each record uses 35 bytes plus its ID's UTF-8 byte length and the payloads
selected by its seven flags. The flags occur immediately before their own
payloads. For example, `TrunkDoor` occupies [122, 189), with an item size
at 139, 16 item bytes at 143 and door state at 164. The final entity extension
flag was false for every part.

| Payload | Count | Observed framing after its flag |
| --- | ---: | --- |
| Installed item | 38 | i32 byte count excluding itself, followed by that many opaque item bytes |
| Item container | 6 | UTF type equal to part ID, explored boolean, i16 group count, groups, looted boolean, i32 capacity |
| Mod data | 11 | Version-253 table, each 29 bytes with i32 count 1, tag 0 UTF `contentAmount`, tag 1 f64 value |
| Radio | 1 | Device data in [4452, 4629), detailed below |
| Light | 4 | Active boolean, f32 offsets X and Y, f32 intensity and distance, i32 focusing |
| Door | 6 | Three booleans as above |
| Window | 6 | Condition byte and open boolean |

Containers begin at 235, 383, 547, 676, 1018 and 1783. Their group counts
are 1, 1, 0, 2, 3 and 4. A group has a positive i32 instance count and
one sized item. Each additional instance adds an i32 ID. All eleven groups
here were singletons. The reference reader checks sizes against the remaining
packet and the eight-byte common item prefix, with a 64 MiB per-container
logical expansion limit. It never expands copies or interprets item bytes.
A separate 4,094-byte `Base.PickUpTruck` had a current key at 3814 with
an i32 size of 122 at 3815 and item data at 3819.

The device carries a UTF name, two-way boolean, i32 transmit and microphone
ranges, mute boolean, f32 base volume range and volume, then portable,
television, high-tier and powered-on booleans. Next come i32 channel,
minimum and maximum, battery-powered and battery-present booleans, f32
power and use deltas, and i32 headphone type. Presets were present at 4525
with i32 maximum 10, i32 count 4 and four UTF station name plus i32 frequency
pairs. At 4624 the device ends with i16 media index, i8 media type, a boolean
guarding a UTF media item (absent here) and the no-transmit boolean.

The vehicle ID repeats at 5099. Server authorization begins at 5156,
interpolation length 122 at 5162, wheel count 4 at 5220 and the marker at
5286. Four i16 values of −1 finish the packet. Across the first 49 full
updates in the same run, each populated model matched the part names and
order in the catalog. For example, two `PickUpVanLightsStatePolice`
updates with 32 and 31 installed items both contained 36 parts. The tail
confirms the seat count. Empty seats are indistinguishable.

| Script after `Base.` | Part records | Empty places |
| --- | ---: | ---: |
| `CarNormal`, `CarTaxi2`, `ModernCar02` | 41 | 4 |
| `SmallCar` | 39 | 4 |
| `PickUpVanLightsFire`, `PickUpVanLightsStatePolice`, `VanAmbulance` | 36 | 2 |
| `PickUpTruckLightsFire` | 35 | 2 |
| `PickUpTruck` | 34 | 2 |
| `VanSeats_Prison` | 43 | 6 |

The first 40 complete updates from the later trip contained 38 populated
vehicles and two empty wrecks. All populated records matched catalog part
order. These additional scripts used the same framing, including one i16
per empty place. The frame numbers are the first observation of each script
in the order shown.

| Script after `Base.` | Part records | Empty places | Trip frames |
| --- | ---: | ---: | --- |
| `PickUpVan`, `Van`, `StepVan`, `PickUpVanMccoy`, `SportsCar` | 35 | 2 | 770, 4532, 6072, 7770, 9505 |
| `SmallCar02` | 37 | 4 | 1095 |
| `SUV`, `CarStationWagon`, `CarStationWagon2`, `ModernCar` | 41 | 4 | 5995, 9780, 10705, 10785 |
| `CarLightsKST` | 42 | 4 | 8965 |
| `VanSeats` | 43 | 6 | 10710 |

The offline reader checks the listed counts and the exact empty-seat tail.
Other scripts retain the earlier zero-place layout without populated item,
container, table, device or light options. The client handles a populated
record through the same load path described under [Client binding](#client-binding).
Parsing grants no server authority to replay or create the captured state.

Evidence includes `VehiclePart.save`, `InventoryItem.saveWithSize`,
`ItemContainer.save`, `CompressIdenticalItems.save`, `KahluaTableImpl.save`,
`DeviceData.save`, `DevicePresets.save`, `VehicleLight.save` and
`VehiclePassengers.write`. Multiple copies per group, attached media, entity
extensions, item subtype semantics and occupied seats remain **UNVERIFIED**.

## Stationary CarNormal

The server can introduce an intact, stationary `Base.CarNormal` to an
admitted viewer on reliable ordered channel 0. No request fields are
accepted in this direction. The caller supplies the vehicle and key IDs,
mechanical ID, a reserved item range, world position, normalized Y/W
rotation, HSV color, fuel amount, engine state, door opening flags, seats
and authority. The model uses skin zero, the observed north-facing
moving-object direction, a separate physics quaternion, height 0.33306,
four stationary wheel samples, zero motion time and no towing. Only the
saved moving-object coordinates are clamped within their tile.

The selected configuration is a repaired vehicle with 41 named parts in
script order. The four places, seat parts 2–5 and side doors 19–22 all
use front left, front right, rear left and rear right order. Door state
is open, locked, lock broken. All locks are intact and unlocked. All six
windows are closed at condition 100. Engine, heater and cabin are intrinsic
parts. The radio slot remains empty. It has an install table, so
`VehicleParts.isPartMissingUninstallableItem` does not force its creation.
There is no device payload, radio preset or trunk loot in this projection.
Four installed bulbs carry the observed front and rear light geometry.

### Headlights and horn

The stationary CarNormal projection retains the headlight and horn
switches for a newly introduced viewer. In the [full sample](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
the headlight byte is at 114 and the horn byte at 116, separated by
the created flag. `BaseVehicle.save/load` stores both flags after the
key identifier and before the part list. Each of the four installed
bulbs has a light-present byte followed by the active flag from
`VehicleLight.save/load`, then offset, intensity, distance and focus.
The active flags use the same charged-battery and installed-bulb
conditions as [ID 70](game-070-VehicleUpdate.md#headlights-and-horn).
The brake indication remains separate. These fields neither start
the engine nor transfer control.

**UNVERIFIED** — a full-update recording with powered headlights or
an active horn. The switch positions and lamp records follow the
client's version 253 readers and writers.

### Hood and trunk

The [CarNormal save](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
identifies `TrunkDoor` at part 0 and `EngineDoor` at part 11. Both
are installed doors. Each part's door-present byte is 1, followed
by the three one-byte values from `VehicleDoor.save/load`. The open
bit reflects the corresponding server state. Locked and lock broken
are both zero. Neither panel changes the adjacent container or seats.
A newly introduced viewer receives both states, including after a
[panel request](game-122-NetTimedAction.md#hood-and-trunk-requests).
Later changes use a [door delta](game-070-VehicleUpdate.md#hood-and-trunk).
**UNVERIFIED** — a captured full update with either panel already open.

### Installed items

The 37 installed items use the advertised world dictionary. A server-owned
range of 41 consecutive positive IDs assigns each item the first ID plus
its part index, reserving even the gaps. The Build 42.23.0 client scripts
`vehicle_car_normal`, `vehicle_car_normal_template` and their part templates
select mechanic type 1. `VehicleScript.Loaded` appends this type to specific
items. Bulbs use the unsuffixed item. All selected scripts have maximum
condition 100. `InventoryItem.loadItem` resolves the i16 registry key and
requires the installed item's size to match its own loader.

| Version 253 item | Bytes after the i32 length | Fields |
| --- | ---: | --- |
| Intact ordinary part | 16 | i16 registry key, byte 255, i32 instance, byte 0x40, i32 flags 0x02002000, f32 wet cooldown 0 |
| Vehicle battery | 16 or 20 | Byte 0x41 adds i32 uses before the flags unless there is precisely one use. The implicit one-use form is the ordinary 0x40 layout. |
| Brake | 20 | Byte 0x40, flags 0x02202000 append i32 maximum capacity 40. |
| Seat, trunk, glove box, tank, tire | 24 | Byte 0x60 inserts f32 current amount before the flags. Flags 0x02202000 append i32 maximum capacity. |

These shapes follow `InventoryItem.save/load`. The client defaults to
maximum condition unless the damage flag is set. The high flags encode
initialization, wet cooldown and optional maximum capacity. A read-only
check of installed item headers in the 5295-byte CarNormal confirmed the
masks, with an additional condition byte on damaged parts. The shared
fixture redacts all item contents. It can verify boundaries, not identity.

The `CarBattery1` script sets a use delta of 0.00001.
`DrainableComboItem.setCurrentUsesFloat` divides a unit-interval charge
by that delta in single precision and rounds to the nearest integer,
ties upward. The result ranges from zero to 100000. The client multiplies
the count by the same delta for the remaining fraction. Empty and one-use
batteries are distinct. Their exact wire forms remain **UNVERIFIED** in
vehicle captures. A server may retain a non-full charge across subsequent
vehicle publications.

`VehicleParts.setScript` reapplies installed items. In
`VehiclePart.doInventoryItemStats`, the item's current amount sets
`contentAmount`, so both must match. The six explored, empty containers
hold zero groups and capacities 55 (trunk), 20 (each seat) and 5 (model
glove box). Their amounts are zero. The normal tank holds 0–49 game fuel
units. Modern tires hold 40, with 1.6 friction. Modern suspension uses
compression 3.83 and damping 2.88. These values come from the selected
item definitions and the model's glove box override.

### Engine and driver

`VehiclePart.repair` and `BaseVehicle.updatePartStats` give quality
100 and power 4000, with loudness 32 for the modern muffler at the
default multiplier. The independent running flag reaches
`VehicleEngine.load`. When running, `VehicleEngine.addToWorld` uses
the default script idle speed of 750 RPM. An idling vehicle can have
no occupants. This projection requires positive fuel for a running
engine and never carries an ignition key.

The four booleans immediately after the final part are key on door,
hotwired, hotwire broken and keys in ignition (`BaseVehicle.save/load`).
Only the second is selectable in this projection. An intact, already
hotwired car allows keyless starting in `BaseVehicle.tryStartEngine`.
`ISVehicleDashboard` shows the corresponding indicator. The driver's
`ISVehicleMenu` can offer Start Engine when the engine is working and
stopped. That choice schedules a separate `ISStartVehicleEngine` action.
This server-owned flag performs no hotwiring, creates no key and does
not bypass checks on the driver, fuel, battery or engine. The client
experience when restarting this specific car remains **UNVERIFIED**.

Authority and occupants follow the serialization above. With no driver,
or a driver seated before starting the engine, the server can retain
authority (0, −1). `VehicleEnterPacket.processServer` and
`VehicleSwitchSeatPacket.processServer` grant control on entry to seat
zero only when the engine is already running. A transition to Running in
`BaseVehicle.onEngineStateChanged` also grants control to a seated driver.
Driver authority is (3, ID) where ID is the same OnlineID as passenger zero.
The projection rejects an assigned controller who does not occupy seat
zero or a running car with a driver but no driver authority.
`BaseVehicle.netPlayerFromServerUpdate` interprets 3 as local on the
owner's client and remote elsewhere. `VehiclePassengers.parse` applies
occupied seats to known remote players and requests missing players.
It cannot place the local player in a seat by itself.

The [encoder checks](../../../crates/protocol/tests/vehicle_car.rs)
compare the saved part layout and stationary pose with the sanitized
sample and inspect generated items separately. Ruzoid publication,
occupied full-update tails, the empty radio configuration and actual
driving with this engine state remain **UNVERIFIED** on a stock client.

## Initial brake indication

In Build 42.23.0 `BaseVehicle.save` and `VehicleFullUpdatePacket` do
not serialize the driver's transient brake indication. A new viewer of
a braking CarNormal receives the full record first and a separate
[light update](game-070-VehicleUpdate.md) on the same ordered channel.
A viewer who previously received a lit state also needs the unlit value
when reintroduced after missing a release. This is projection of the
current state, with no new driver command or gameplay event.

## Trunk lock

For a newly introduced CarNormal the [trunk lock](game-122-NetTimedAction.md#trunk-lock-requests)
can be set on the closed lid. Part zero in the [full sample](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
stores the door-present byte at offset 163, followed by open, locked
and broken at 164–166. In this sample all three flags are zero.
`VehiclePart.load` reads the installed door through `VehicleDoor.load`.
`BaseVehicle.isTrunkLocked` consults this part. The locked projection
changes only byte 165 for the same installed item size. The encoder
keeps the hood and passenger locks intact and unlocked. A simultaneously
open and locked trunk is outside this projection. Subsequent changes
use [70](game-070-VehicleUpdate.md#trunk-lock).
**UNVERIFIED** — a captured introduction with this trunk locked.

## Cargo

The server includes known direct contents when first publishing a
CarNormal on ordered channel 0. `VehicleFullUpdatePacket.parse`
registers the vehicle after loading its save. A repeat for a known
vehicle loads a temporary object and updates its pose. Later inventory
changes need [125](game-125-AddInventoryItemToContainer.md#vehicle-cargo)
or [126](game-126-RemoveInventoryItemFromContainer.md#vehicle-cargo).

The [stock save](../../../crates/protocol/tests/fixtures/vehicles/car-normal.bin)
establishes six compartments. Its TruckBed at part 1 holds one group
of one 16-byte item, starting at offset 246 including the group count.
That particular part has capacity 37. The [repaired model](#installed-items)
uses base capacity 55. Parts 2–5 are seats in passenger order with capacity
20 each. Part 6 is GloveBox with capacity 5. The lid at part zero
carries the lock separately. A [transfer](game-120-ItemTransaction.md#carnormal-cargo)
uses these same indices.

`VehiclePart.save/load` stores the installed item and a separate
container-present byte. `ItemContainer.save/load` then stores the UTF
part name, explored byte, standard i16 group count and version-253
groups, looted byte and i32 base capacity. In this projection the
containers are explored and the looted flag stays clear. Each direct
item has its own group and instance. `VehiclePart.setContainerContentAmount`
clamps the server's nonnegative contents weight to base capacity.
The installed item's f32 current capacity and the part's f64
`contentAmount` both carry that clamped value. `ItemContainer.hasRoomFor`
can allow one item up to weight 50 on a previously empty, unoccupied
seat. `BaseVehicle.isSeatHoldingItems` treats contents exceeding a
quarter of base capacity as occupying the seat.

Ruzoid bounds this projection to 32 direct instances per compartment
and 16 KiB per complete vehicle envelope. The group budget is 12,646
bytes after reserving 3,700 for the empty save and 38 for optional
heater settings. IDs must be unique across
all six lists and disjoint from the installed parts' reserved range.
The caller supplies actual weights and controls access. **UNVERIFIED** —
a live reload with Ruzoid cargo and interactions with nested inventories.

## Heater settings

The zero-based index of Heater in the checked CarNormal part sequence is
12, immediately after EngineDoor. `VehiclePart.save` places the mod-data
presence byte directly after the optional container. A previously untouched
Heater has no item, no container and no recorded settings. A configured
one carries a true presence byte and the same 38-byte version-253 table
as the [ID 70 heater update](game-070-VehicleUpdate.md#heater-control).
There is no part index, update length or terminator inside this saved
table. The device flag follows the last boolean. `VehiclePart.load`
restores both dial and power before the client opens its heater panel.

The empty full save grows by 38 bytes, at most 3,738 before cargo.
The optional projection keeps an inactive setting even with a stopped
engine. This keyless model requires a running engine for an active
setting. No cabin heat or power draw is inferred. A full update with
configured heater on the target client is **UNVERIFIED**.
