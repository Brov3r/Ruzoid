# Teleport

[Packet index](README.md#two-player-observations) · Game ID 223 · `86 00 df` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 1 | 17 | 1 | R | 5825 | 5825 |

Reference: `PacketTypes.PacketType.Teleport` and `TeleportPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Notify a player of a teleport. N5825 carries a short online ID and three f32 destination coordinates. This is a server notification. It does not authorize a client to reposition itself.

The 17-byte record uses an i16 OnlineID followed by big-endian XYZ
in world tiles. The codec preserves fractional positions and rejects
nonfinite or out-of-world values.

`TeleportPacket` declares `TeleportToCoordinates` for a client request.
The receiving client skips dead or missing players, leaves any vehicle,
clears the seated state, resets movement, replaces current and previous
positions and sends a player update. The server must establish the new
authoritative position before checking subsequent movement.

**UNVERIFIED** — A client request on the wire, privileged authorization
in Ruzoid and live reconciliation after teleporting.
