# ZombieHitThumpable

[Packet index](README.md#two-player-observations) · Game ID 163 · `86 00 a3` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 325 | 23–41 | 2 | RO-0 | 2397 | 17054 |
| M | Server | 325 | 23–41 | 2 | RO-0 | 2410 | 17055 |
| N | Client | 213 | 23 | 1 | RO-0 | 45 | 29124 |
| N | Server | 333 | 23 | 1 | RO-0 | 46 | 29126 |

Reference: `PacketTypes.PacketType.ZombieHitThumpable` and `ZombieHitThumpablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Group hits against objects. A short count precedes pairs of short zombie IDs and thumpable references. The object locator is not a player ID.

**UNVERIFIED** — Target subtypes, distance checks and object damage.

## Build 42.23.0 reference layout

Both directions. An i16 nonnegative count precedes that many records of i16 zombie ID, three f32 tile coordinates and i32 object index. The server validates each zombie and object before relaying thumps.

Source: `PacketTypes.PacketType.ZombieHitThumpable` and `ZombieHitThumpablePacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
