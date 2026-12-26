# ChangeTextColor

[Packet index](README.md) | Game ID 213 | `86 00 d5`

## Build 42.23.0 reference layout

Both directions. An i16 player reference and three f32 color components (red, green and blue) set speech color. The server resolves a local index and relays the online ID to other clients.

Source: `PacketTypes.PacketType.ChangeTextColor` and `GameServer::receiveChangeTextColor, GameClient::receiveChangeTextColor`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Session color

GameServer.receiveChangeTextColor sets the resolved survivor's speech
color and sends a reliable unordered update to other connections.
GameClient.receiveChangeTextColor applies RGB to a known online player
with alpha 1. Ruzoid accepts the primary slot and finite RGB channels
between zero and one inclusive. This is a local bound for normalized
colors. The tick checks the range again after policy edits, suppresses
unchanged values and invalidates the cached [introduction](game-007-ConnectedPlayer.md).
Only viewers of that generation receive the change. The speaking
player's next introduction also carries the approved session color.
Color persistence and live client reception remain **UNVERIFIED**.
