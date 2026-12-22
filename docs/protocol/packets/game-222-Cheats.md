# Cheats

[Packet index](README.md#two-player-observations) · Game ID 222 · `86 00 de` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 10–11 | 2 | RO-0 | 8940 | 13961 |
| N | Server | 6 | 10–12 | 3 | RO-0 | 8941 | 47394 |

Reference: `PacketTypes.PacketType.Cheats` and `CheatsPacket`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

The player requests changes. The server checks each requested flag against role
capabilities and broadcasts the resulting settings. Clients refresh the cheat UI.

i16 local slot in a request or OnlineID in an update, then i32 active count and that
many distinct u8 CheatType ordinals (0–24). See PlayerCheats.save and CheatType.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.Cheats` and CheatsPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
