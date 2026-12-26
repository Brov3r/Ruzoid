# HaloText

[Packet index](README.md#two-player-observations) · Game ID 21 · `86 00 15` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 12 | 74–80 | 3 | R | 22350 | 47658 |

Reference: `PacketTypes.PacketType.HaloText` and `HaloTextPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Show short feedback over a survivor. The server addresses the player by a short ID, followed by UTF text and a UTF separator for the client's overhead notification. This does not open a chat channel.

N22350 has an i16 OnlineID followed by two UTF fields. Each starts
with a signed i16 UTF-8 byte count. Both strings are present. All 12
observations end immediately after the separator.

**UNVERIFIED** — text aggregation and duration on this client.

[Sanitized fixture tests](../../../crates/protocol/tests/object_events.rs)

## Trade partner departure

`HaloTextPacket.write` and `processClient` carry a server-selected string
to `HaloTextHelper.addText` for one resolved player. The helper also
supports a line-break separator (`[br/]`) for adjacent notices. Delivery
is reliable without ordering. The text may arrive before the trade UI
closes, so it has no effect on the agreement itself.

Ruzoid uses this general feedback channel to tell the remaining player
that a partner disconnected during an open [exchange](game-266-TradingUIUpdateState.md).
The recipient is the remaining player's online ID. The message is fixed
and contains no user data. An invitation alone or an exchange already
handed to settlement cannot trigger this notice. This trigger is a Ruzoid
policy. Stock UI rendering and aggregation are **UNVERIFIED**.
