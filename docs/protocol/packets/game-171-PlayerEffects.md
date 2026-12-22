# PlayerEffects

[Packet index](README.md#two-player-observations) · Game ID 171 · `86 00 ab` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 693 | 41 | 1 | RO-13 | 461 | 17060 |
| N | Server | 1353 | 41 | 1 | RO-13 | 33 | 47959 |

Reference: `PacketTypes.PacketType.PlayerEffects` and `PlayerEffectsPacket`. Observed sizes are samples, not protocol limits.

## Medication effects

After the envelope and i16 OnlineID, the server sends two f32 values for
sleeping tablet effect and delta, an i32 sleeping pill count and three
pairs of f32 effect and delta values for beta blockers, antidepressants
and pain relief. Numbers use big endian. Each message has 41 bytes.

N33 is an inactive sample. N9456 contains a sleeping tablet effect, delta
and count. In N24749 the delta is zero while the effect and count persist.
A timer can cross zero, so the codec accepts finite negative effects.
The time evolution of these values remains **UNVERIFIED**.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
