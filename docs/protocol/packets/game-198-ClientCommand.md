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
