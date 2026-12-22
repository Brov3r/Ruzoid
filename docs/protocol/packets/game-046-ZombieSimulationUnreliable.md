# ZombieSimulationUnreliable

[Packet index](README.md#two-player-observations) · Game ID 46 · `86 00 2e` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 214 | 341–2521 | 153 | R U | 557 | 17017 |
| N | Client | 3656 | 33–2085 | 320 | R U | 29 | 48022 |

Reference: `PacketTypes.PacketType.ZombieSimulationUnreliable` and `ZombieSimulationUnreliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report routine movement of client-simulated zombies. ZombieSimulationPacket starts a counted list with an i16 length. Each ZombiePacket identifies a zombie by i16 ID and selects changed fields with an update byte. Positions, outfit, health, flags and target depend on the update. The server needs to check simulation ownership before accepting state.

**UNVERIFIED** — All update masks, target references and authority transfers.
