# GameEntity

[Packet index](README.md#two-player-observations) · Game ID 301 · `86 01 2d` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 108 | 50–79 | 16 | RO-0 | 10523 | 10680 |

Reference: `PacketTypes.PacketType.GameEntity` and `GameEntityNetwork`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

A client requests entity data or announces use. The server resolves occupancy and
broadcasts the resulting state or answers a synchronization request. The client
updates its user association. See GameEntity.onReceiveEntityPacket and
EntityPacketType. Component-specific serializers are excluded.

i64 nonnegative entity ID, i16 inventory owner OnlineID or −1, i16 component ID (−1
for entity scope) and i16 EntityPacketType. The reference codec supports entity
scope. UpdateUsingPlayer (1000, both ways) carries bool occupied followed when true
by UTF username and i16 OnlineID. RequestSyncGameEntity (1002, client) has no
suffix. SyncGameEntity (1001, server) carries bool occupied and optional i16
OnlineID then i8 component count. Only the zero-component snapshot is supported.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.GameEntity` and
GameEntityNetwork.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
