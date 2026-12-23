# PlayWorldSound

[Packet index](README.md#two-player-observations) · Game ID 183 · `86 00 b7` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 29 | 1 | R | 10451 | 15434 |
| N | Client | 44 | 29 | 1 | R | 558 | 47977 |
| N | Server | 43 | 29 | 1 | R | 15563 | 47982 |

Reference: `PacketTypes.PacketType.PlayWorldSound` and `PlayWorldSoundPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Play a sound at a tile. N558 and N15563 have i32 X and Y, signed byte Z, UTF sound and i32 index. The sampled index is -1.

All 89 complete M/N messages use a nonempty ASCII sound name with an
i16 UTF-8 byte length and the standalone index −1. The codec limits the
name to 128 letters, digits or underscores and never resolves a file.
Both directions use the same structure.

`PlayWorldSoundPacket` selects other fully connected peers by relevance.
The reference starts at 70 tiles and may extend the radius using the
maximum distance of a sound clip. On the client, the index −1 selects
standalone playback. The other branch looks up an object at the square
and checks for a trap. Passing arbitrary client indices through to
observers would require validating the destination object first.

**UNVERIFIED** — Other indices on the wire, asset permissions and actual
per-cue propagation distances.

## Standalone window sound on Ruzoid

For a local window break, `IsoWindow.smashWindow` calls
`SoundManager.PlayWorldSound` with `SmashWindow`. The client plays the
cue locally and `GameClient.PlayWorldSound` sends ID 183 with index −1.
The [sanitized samples](../../../crates/protocol/tests/fixtures/README.md)
use a replacement key. The allowlist comes from these call sites.
`VehicleWindow.damage` returns after sending a client command in multiplayer,
so a client cannot request `VehicleWindowSmash` through this path.

The tick accepts only `SmashWindow` on the sender's tile or an adjacent
tile on the same floor. Each session has two attempts per one-second
window within the shared effect budget. A validated request passes through
the [sound policy](../../EVENTS.md#current-decisions) once. A veto or invalid
request produces no output. The original sender gets no echo.

Ruzoid shares one reliable unordered cue among current observers within
70 tiles of the sound on each horizontal axis, following the position
check in `UdpConnection.RelevantTo`. Delivery requires the same visible
sender generation. This conservative policy omits clip-specific extensions
and loading-area overrides. It authorizes playback only. It cannot verify
the presence of a window and changes neither glass nor AI noise.

**UNVERIFIED** — Playback on a second stock client connected to Ruzoid.
