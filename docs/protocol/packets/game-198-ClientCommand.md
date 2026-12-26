# ClientCommand

[Packet index](README.md#two-player-observations) · Game ID 198 · `86 00 c6` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 4 | 119–550 | 4 | R | 222 | 1364 |
| M | Client | 10 | 115–544 | 8 | R | 481 | 7485 |
| N | Client | 5 | 116–542 | 4 | R | 4161 | 47774 |
| N | Server | 1 | 80 | 1 | R | 9226 | 9226 |
| R | Client | 2 | 119–545 | 2 | R | 658 | 658 |

Reference: `PacketTypes.PacketType.ClientCommand`. Observed sizes are samples, not protocol limits.

## Interpretation

Invoke a gameplay command. The client supplies a local player byte. Module and command UTF strings and a flag for optional table arguments follow. The reverse form omits the local player. The command determines the argument schema.

**UNVERIFIED** — Per-command permissions, argument types and effects. No generic command executor is implied.

## Build 42.23.0 reference layout

Both directions. Client requests prefix an i8 local player index (minus one selects any player on the connection). Both directions carry UTF module and command, then a boolean indicating an arguments table. TableNetworkUtils uses i32 count and tagged pairs (0 UTF, 1 f64, 2 nested table, 3 boolean). Values requiring item, direction or corpse tags are outside this subset. The receiver dispatches to the requested module. Ruzoid does not execute scripts.

Source: `PacketTypes.PacketType.ClientCommand` and `GameServer::receiveClientCommand, GameClient::receiveClientCommand`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Vehicle ignition

`CarController` requests ignition when a driver applies positive engine
force while Idle. `BaseVehicle.resumeRunningAfterLoad` uses the same
command. `GameClient.sendClientCommandV` with no arguments delegates to
`sendClientCommand` with no table. The complete supported request is
27 bytes including the game envelope.

| Field | Encoding | Meaning |
| --- | --- | --- |
| Envelope | 86 00 c6 | Client command ID 198 |
| Local slot | i8 0 | This connection's primary driver |
| Module | u16 7, ASCII `vehicle` | Vehicle controls |
| Command | u16 11, ASCII `startEngine` | Start the occupied vehicle |
| Arguments | u8 0 | No table follows |

Only this exact command can request keyboard ignition. The client supplies neither a
vehicle nor an ignition key. The server requires the active driver's
generation, Idle state and the same hotwire and battery checks as
[manual ignition](game-122-NetTimedAction.md). It starts the
[engine transition](game-070-VehicleUpdate.md#engine-transitions)
once. This command has no timed reference or timed receipts. A veto
leaves the vehicle Idle without producing a successful update.
No resources or command interpreter are loaded from the game.
The [stock request](../../../crates/protocol/tests/fixtures/vehicles/start-engine-command.bin)
was received on the second Ruzoid drive at 16:17:04. The first engine
update followed at 16:17:04.168, and a driver grant followed at
16:17:05.674. The client then reported nonzero forward and reverse
speeds. The fixture has no account, driver or world identifier.
Other commands and disconnected recovery remain **UNVERIFIED**.

## Driver stoplights

The Build 42.23.0 client sent these two 42-byte commands during the
Ruzoid road run. Frames [655](../../../crates/protocol/tests/fixtures/vehicles/stoplights-on-command.bin)
and [660](../../../crates/protocol/tests/fixtures/vehicles/stoplights-off-command.bin)
differ only in the last byte. Offsets include the game envelope.

| Offset | Encoding | Meaning |
| ---: | --- | --- |
| 0 | 86 00 c6 | Client command ID 198 |
| 3 | i8 0 | Primary local player |
| 4 | u16 7, UTF `vehicle` | Vehicle module |
| 13 | u16 15, UTF `setStoplightsOn` | Requested brake light switch |
| 30 | u8 1 | Argument table present |
| 31 | i32 1 | Exactly one key and value |
| 35 | u8 0, u16 2, UTF `on` | String key |
| 40 | u8 3, u8 1 or 0 | Boolean tag and requested state |

`CarController.updateBrakeLights` sends the occupied driver's command
when the brake state changes and applies the switch locally. The packet
does not identify the vehicle, supply a braking force or request a timed
action. The server must resolve the admitted primary driver and current
vehicle independently. Only the exact recorded name, slot, single key
and canonical boolean are accepted. No table is executed. A changed
switch is projected with a separate [light update](game-070-VehicleUpdate.md#driver-stoplights).
`BaseVehicle.setStoplightsOn` does not mark the light mask on an unchanged
value. There is no ID 198 acknowledgement for this command.

**UNVERIFIED** — other slots, additional arguments and the correspondence
between a particular command and an individual ID 70 in a single recording.
The [tests](../../../crates/protocol/tests/vehicle_stoplights.rs) use
independent observations for the two directions.

## Brake indication authority

`CarController.updateBrakeLights` predicts a brake change locally. Only
the active seat-zero owner can change the sedan's brake indication.
Ruzoid coalesces consecutive reports of the same value for that driver.
A veto corrects only the driver's prediction with the authoritative
[ID 70](game-070-VehicleUpdate.md). Leaving the driver's seat releases
the indication even if the client disconnects. Neither operation changes
velocity, the parking brake, charge, fuel or component condition.

## Headlight and horn commands

The 16:24:04 Ruzoid road run contains these primary-slot requests.
The [client fixtures](../../../crates/protocol/tests/vehicle_signals.rs)
preserve the complete 86 00 c6 envelope, i8 slot 0, UTF module
`vehicle`, UTF command, table-present byte 1 and i32 pair count 1.
The table starts with tag 0 and a UTF key. No request supplies a
vehicle ID or a duration.

| Frame | Command | Key | Value | Bytes |
| ---: | --- | --- | --- | ---: |
| [93](../../../crates/protocol/tests/fixtures/vehicles/horn-start-command.bin) | `onHorn` | `state` | tag 0, UTF `start` | 42 |
| [94](../../../crates/protocol/tests/fixtures/vehicles/horn-stop-command.bin) | `onHorn` | `state` | tag 0, UTF `stop` | 41 |
| [119](../../../crates/protocol/tests/fixtures/vehicles/headlights-on-command.bin) | `setHeadlightsOn` | `on` | tag 3, u8 1 | 42 |

`ISVehicleMenu.onToggleHeadlights` requests the inverse of the current
switch. Boolean zero requests off. The radial menu, dashboard and horn
keys select the driver. `ISVehicleMenu.onHornStart` checks for positive
battery charge. Stopping the horn has no such charge requirement.
The command handlers in the installed client's `VehicleCommands.lua`
resolve the player's vehicle. Ruzoid checks the active driver explicitly
before applying a command. No ignition or physics grant is implied.
There is no timed action receipt. The client receives the corresponding
[light or sound fields](game-070-VehicleUpdate.md#headlights-and-horn).
The command decoder never interprets arbitrary names, keys or values.

**UNVERIFIED** — the headlight-off command on the wire, passenger-originated
requests and timing between these client commands and updates from
the independent reference recording.

## Driver switches in Ruzoid

The stock client's `ISVehicleMenu` and `ISVehicleDashboard` put the
horn and headlight controls at the driver's seat. The local test at
16:24:24–16:24:41 included horn start and stop and repeated `on=true`
headlight commands with no response on the earlier release.
Ruzoid requires the introduced seat-zero owner even with the engine
off. Horn start requires battery charge. A change to either switch
publishes the relevant [ID 70](game-070-VehicleUpdate.md) block to
visible clients. A veto only projects current state back to the sender.
The horn stops when the driver leaves. Mechanical wear, discharge from
lamps and remote audible range remain **UNVERIFIED**.

## Heater command

The 16:24:04 Ruzoid road run supplied identical complete 55-byte
client bodies at 159, 166 and 263. The [first sample](../../../crates/protocol/tests/fixtures/vehicles/heater-command.bin)
requests an active heater at the neutral dial position. The client
identifies the primary player, with no vehicle or part ID.

| Offset | Type | Field |
| ---: | --- | --- |
| 0 | Three bytes | Game envelope 86 00 c6 |
| 3 | i8 | Primary local slot zero |
| 4 | UTF | Module `vehicle` |
| 13 | UTF | Command `toggleHeater` |
| 27 | u8 and i32 | Arguments present (1), two entries |
| 32 | u8 and UTF | String key (0), `on` |
| 37 | u8 and u8 | Boolean tag 3 and active flag 0 or 1 |
| 39 | u8 and UTF | String key (0), `temp` |
| 46 | u8 and f64 | Number tag 1 and exact dial setting |

`ISVehicleACUI.addKnobValues` supplies seven signed positions −25,
−15, −8, 0, 8, 15 and 25. The setting is a relative dial value.
`ISVehicleACUI.onClick` sends the inverse of the locally known active
flag. `changeKnob` sends the current flag. Both supply the new dial
position. Repeating the same request therefore requests the same state.
`updateButtons` enables the power button when the engine runs or keys
are in the ignition. The published CarNormal has no ignition key.
`ISVehicleMenu` can display the UI inside a vehicle. Authority and the
current vehicle must be checked separately. Neither field can supply
a position, component key or arbitrary Lua table to the server.

The [ID 70 part update](game-070-VehicleUpdate.md#heater-control) stores
the requested values for display. This is separate from cabin temperature.
**UNVERIFIED** are live commands with a nonzero setting or off state,
passenger authority, alternative key order, a missing flag and matching
the client command with an update from the same session.
