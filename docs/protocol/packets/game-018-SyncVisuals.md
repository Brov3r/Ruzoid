# SyncVisuals

[Packet index](README.md#two-player-observations) · Game ID 18 · `86 00 12` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 1387 | 1 | RO-0 | 1877 | 1877 |
| M | Server | 32 | 1157–3917 | 13 | RO-0 | 1378 | 7100 |
| N | Client | 6 | 1157–1165 | 2 | RO-0 | 10125 | 30243 |
| N | Server | 16 | 1157–1847 | 5 | RO-0 | 10127 | 30245 |

Reference: `PacketTypes.PacketType.SyncVisuals` and `SyncVisualsPacket`. Observed sizes are samples, not protocol limits.

## Layer details

A [ConnectionPlayer](game-016-HumanVisual.md) i16 and a u8 layer count
precede a list in the current clothing order. `SyncVisualsPacket` sends
18 body regions per layer. Each region has four one-byte flags for
basic, denim and leather patches and a hole, followed by f32 dirt and
blood fractions. The patch count is zero. Clothing is present, followed
by two f32 overall dirt and blood levels and an i32 condition. This uses
230 bytes per layer for the observed cases.

A final boolean indicates whether a primary hand weapon contributes its
i32 instance ID and f32 blood level. Five layers without the weapon take
1157 bytes in N29149 and N10130. The same count with a weapon takes
1165 bytes in N10125 and N10127. N10141, N14532 and N14534 contain six,
seven and eight layers. Ruzoid bounds this list at 32 layers and requires
the entire declared region sequence before reading a weapon.

**UNVERIFIED** — extra patch records and non-clothing layers.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
