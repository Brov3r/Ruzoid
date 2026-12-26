# PlayerLeaveChat

[Packet index](README.md) · Game ID 271 · `86 01 0f` · **Server → client**

## Build 42.23.0 reference layout

The server signals lost membership. The client ignores departures from permanent
channels and removes supported group or private chat state.

i32 chat ID and i32 ChatType value in that order. See
ChatManager.processLeaveChatPacket.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.PlayerLeaveChat` and
GameClient.receivePlayerLeaveChat.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid delivery

ChatBase.sendPlayerLeaveChatPacket writes the channel number before
the type. ChatType.faction has value 4. After a successful
[removal](game-247-FactionRemoveMember.md) or [disband](game-251-FactionDisband.md),
the tick clears the channel grant and sends the reliable departure only
to sessions losing access. Revocation also applies when the output
queue cannot accept the notice. This is a consequence of the durable
decision and has no separate veto.

**UNVERIFIED** with a live client for this transition.

## Private dialog cleanup

ChatServer.disconnectPlayer closes a whisper when one peer goes away.
ChatBase.close and leaveMember send the same record with ChatType.whisper
value 1. ChatManager.processLeaveChatPacket removes both the named
conversation and the chat ID. Ruzoid checks the stored peer generation
before removing its grant and notifying the remaining session. Live
behavior on reordered join and leave messages is **UNVERIFIED**.
