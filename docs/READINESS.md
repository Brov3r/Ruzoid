# Server readiness

**Build 42.23.0** · [Generated chart](../assets/packet_coverage.svg) · [Packet audit](protocol/REGISTRY.md) · [Map census](../tools/map-audit.md)

The chart counts selected end-to-end goals for Ruzoid with an unmodified
client and Steam transport disabled. Each row counts once. The percentage is
the share of listed checks observed in game. It cannot predict release dates,
effort remaining or compatibility with every game feature. Administration,
zombies and animals are separate workstreams.

- **Live** requires a recorded successful result on Ruzoid with a stock
  client. Check the linked run for the date, number of players and limits.
  The generator does not start a client or repeat past observations.
- **Test** requires a passing named server test in the current run.
  A stock client still needs to confirm the same outcome.
- **Partial** has some working behavior, with a specific gap in the goal.
- **Missing** has no successful server path for the requested outcome.
  Parsing a packet or refusing an action earns no credit.

Only Live contributes to the headline. A subsequent regression demotes
the affected row until a new client run confirms it. Keep the scope stable
when comparing builds. Review each new or changed row with its evidence.
For Test, link the exact Rust test name and source file. For other rows,
link the observation or limitation. The [generator](../.github/scripts/packet_coverage.py)
checks the table and tests before replacing the chart.

## Map coverage

The [independent map census](../tools/map-audit.md#results-for-build-42230)
measures placements separately from end-to-end goals. It verifies all
483,503 static door, window and container declarations on the base map.
The [garage test](../crates/server/tests/unit/udp/replication/items/doors.rs)
uses two captured reports through different sections, commits both
transitions and checks replay after reload. A live Ruzoid client has yet
to confirm this scenario. [Walking and access](COLLISION.md) have separate
server tests for blocked transfers, corrections, stair landings and
committed edges. The [construction tests](../crates/server/tests/unit/udp/replication/items/building.rs)
exercise new frames, demolition, wooden upgrades, a second entry after a
restart, sided barricades and database rollback. A matching address alone
does not establish live behavior.

## Acceptance checks

| Area | Player goal | Status | Evidence or limitation |
| --- | --- | --- | --- |
| Entry and saves | Create a survivor and enter with the full dictionary | Live | [Solo entry](protocol/SOLO.md#observations) |
| Entry and saves | Return to the saved location after restarting the server | Live | [Position restore](protocol/packets/game-007-ConnectedPlayer.md#stock-client-verification) |
| Entry and saves | See a nearby player walk, disconnect and rejoin | Live | [Two stock clients](protocol/packets/game-007-ConnectedPlayer.md#two-stock-clients-on-ruzoid) |
| Entry and saves | Join with a second local character on one connection | Missing | [Additional slots are refused](protocol/REGISTRY.md#mismatches-and-omissions) |
| Items and crafting | Unequip, drop, recover and wear a hat | Live | [Hat ownership](protocol/VERSION.md#one-stock-client-on-ruzoid) |
| Items and crafting | Move a floor item into a worn bag and retrieve it | Live | [Schoolbag transfer](protocol/VERSION.md#one-stock-client-on-ruzoid) |
| Items and crafting | Rip a shirt and move the resulting rags into and out of a cupboard | Live | [Craft and transfer](protocol/SOLO.md#observations) |
| Items and crafting | Transfer an item directly between stationary storage and the floor | Test | [direct_station_floor](../crates/server/tests/unit/udp/replication/items/stationary.rs) |
| Items and crafting | Recover a relocated empty carton at its original site | Test | [carton_return_home](../crates/server/tests/unit/udp/replication/items/cartons.rs) |
| Items and crafting | Craft with multiple ingredients and reusable tools | Partial | [Only a subset of one-input recipes works](INVENTORY.md#in-hand-crafting) |
| Items and crafting | Transfer liquid between vessels and retain the quantity | Missing | [Fluid state is unsupported](AUTONOMY.md#current-implementation) |
| Buildings and map | Break a window and return after a restart to see the changed pane | Live | [Saved window and glass](protocol/SOLO.md#observations) |
| Buildings and map | Open an ordinary door from inside and restore it after reload | Test | [first_indoor_door_survives_reload](../crates/server/tests/unit/udp/replication/items/doors.rs) |
| Buildings and map | Operate an upper-floor window without affecting another level | Test | [multilevel_opening_requires_exact_floor_and_signed_reply](../crates/server/tests/unit/udp/replication/items/openings.rs) |
| Buildings and map | Access two distinct storage objects on the same square | Test | [unstocked_map_storage_two_ordinals](../crates/server/tests/unit/udp/replication/items/discovery.rs) |
| Buildings and map | Find appropriate loot in all supported storage families | Partial | [Some indexed slots start empty](../tools/map-audit.md#results-for-build-42230) |
| Buildings and map | Have walls block movement and access through them | Test | [wall_blocks_motion_and_transfer](../crates/server/tests/unit/udp/replication/items.rs) |
| Buildings and map | Open all sections of a garage door together | Test | [garage_members_share_one_revision](../crates/server/tests/unit/udp/replication/items/doors.rs) |
| Buildings and map | Build a new wall and return after restart | Test | [build_wall_and_restart](../crates/server/tests/unit/udp/replication/items/building.rs) |
| Health and combat | Bandage an injured arm, reconnect and replace the dressing | Live | [Dressing and injury state](protocol/SOLO.md#observations) |
| Health and combat | Step on glass barefoot and receive a single wound | Test | [glass_step_requires_entry_and_commits_once](../crates/server/tests/unit/udp/replication/items/glass.rs) |
| Health and combat | Accept a nearby player's medical examination request | Test | [medical_consent](../crates/server/tests/unit/udp/replication/services.rs) |
| Health and combat | Treat another survivor and consume the correct supplies | Missing | [Treatment of other players](AUTONOMY.md#current-implementation) |
| Health and combat | Manage hunger, thirst and fatigue over time | Missing | [Ongoing needs](AUTONOMY.md#current-implementation) |
| Health and combat | Hit a target and apply weapon damage | Missing | [Only targetless shoves are handled](AUTONOMY.md#roadmap-for-the-entire-game-packet-registry) |
| Health and combat | Die and respawn in the saved world | Missing | [Survivor lifecycle](AUTONOMY.md#current-implementation) |
| Vehicles | Enter the sedan, switch seats and start the engine | Live | [Driver session](protocol/SOLO.md#stock-client-road-session) |
| Vehicles | Drive across map grids and retain the changed position | Live | [Road session](protocol/SOLO.md#stock-client-road-session) |
| Vehicles | Put an item into the trunk and take it back | Test | [trunk_round_trip](../crates/server/tests/unit/udp/replication/items/cargo.rs) |
| Vehicles | Store items on seats and in the glove box | Test | [cabin_storage_uses_part_and_current_row](../crates/server/tests/unit/udp/replication/items/cargo.rs) |
| Vehicles | Control the headlights, horn and brake lights | Test | [lights_horn_and_private_brake_correction](../crates/server/tests/unit/udp/replication/services/sedan.rs) |
| Vehicles | Switch the heater with the engine running | Test | [climate_control_requires_running_car](../crates/server/tests/unit/udp/replication/services/sedan.rs) |
| Vehicles | Drive with server-enforced terrain collision | Test | [collision_rejects_mapped_wall](../crates/server/tests/unit/udp/replication/services/sedan.rs) |
| Vehicles | Attach and tow a trailer | Missing | [Trailer links](VEHICLES.md#operating-sedan) |
| Vehicles | Burn fuel and refill an empty tank | Missing | [Fuel simulation](VEHICLES.md#operating-sedan) |
| Community | Exchange chat messages with another player | Live | [Two-player session](protocol/packets/game-273-ChatMessageToPlayer.md) |
| Community | Complete a two-way trade with a durable history | Test | [bilateral_history](../crates/server/tests/unit/udp/replication/services/exchange.rs) |
| Community | Invite and admit a faction member | Test | [faction_membership_flow](../crates/server/tests/unit/udp/replication/services/membership.rs) |
| Community | Resolve two players competing for the same seat | Test | [contested_seats](../crates/server/tests/unit/udp/replication/services/vehicles.rs) |
| Community | Claim a safehouse and enforce territory rights | Missing | [Territory rules](AUTONOMY.md#current-implementation) |
| World simulation | Set and silence a carried alarm | Test | [carried_change_and_stop](../crates/server/tests/unit/udp/replication/items/alarms.rs) |
| World simulation | Receive an hourly weather bulletin by radio | Test | [station_clock](../crates/server/tests/unit/udp/replication/services/broadcast.rs) |
| World simulation | Experience changing weather including rain and storms | Partial | [Dry climate only](AUTONOMY.md#current-implementation) |
| World simulation | Switch a powered room circuit and remove a light bulb | Partial | [Static light settings only](protocol/packets/game-214-SyncCustomLightSettings.md#independent-table-lamps) |
| World simulation | Cook food on an operating stove | Missing | [Appliance storage without heating](protocol/SOLO.md#additional-player-actions) |
| World simulation | Plow, plant and harvest crops | Missing | [Terrain and farming](protocol/SOLO.md#additional-player-actions) |
