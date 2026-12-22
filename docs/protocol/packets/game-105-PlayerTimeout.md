# PlayerTimeout

[Packet index](README.md) · Game ID 105 · `86 00 69` · **Server → client**

Remove a remote survivor from the client's scene and identity map. The
observer's own [RakNet connection](raknet-15-Disconnect.md) remains open.

## Layout

The complete game body occupies five bytes. The three-byte envelope is
followed by a big-endian signed 16-bit OnlineID in the range 0 through
1023. This ID belongs to the departing survivor. It is independent of the
account database key and the observer's connection-local slot.

## Evidence

In frame 3163 of the two-player no-Steam capture on 2026-12-22, the
reference server sent `86 00 69 00 00` in a reliable unordered record
(flags `40` hex). A fresh [ConnectedPlayer](game-007-ConnectedPlayer.md)
for the same ID followed in frame 3177. Frames 7457 and 7459 carried
`86 00 69 00 04` to both clients, again using reliable unordered delivery.
The first observer received the replacement's remote ConnectedPlayer in
frame 7476. These packets use separate delivery modes, so their observed
arrival order is not guaranteed by the transport.

In Build 42.23.0, `GameServer.disconnectPlayer` removes the player's world
and session associations and broadcasts `PlayerTimeout` to fully connected
clients. `PacketTypes.PacketType` uses the enum ordinal as the game ID.
`PlayerTimeoutPacket` writes only the OnlineID and requests reliable
unordered delivery. The packet carries no ordering index.

`GameClient.receivePlayerTimeout` clears the cached map location, removes
the player from its square and the world, drops the OnlineID mapping and
notifies the scoreboard. If the ID is already absent, the client can
return after clearing the cached position. The client also calls this
routine locally when [motion updates](game-013-PlayerUpdateReliable.md)
stop for more than five seconds.

[Fixture tests](../../../crates/protocol/tests/movement.rs)
