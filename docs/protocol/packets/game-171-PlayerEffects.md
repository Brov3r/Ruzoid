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

## Owner snapshot on entry

`NetworkPlayerAI.syncStats` targets the fully connected owner.
`PlayerEffectsPacket` writes on reliable ordered channel 13. When the
game calendar and player exist, its client parser updates the four
effect pairs and the sleeping pill count. There is no reply.

In the version-253 save, `IsoGameCharacter.save/load` place eight
floats after both i32 hand indices and the fire flag. They are the
antidepressant effect and first-dose delay, the beta blocker pair,
the pain relief pair and the sleeping tablet pair, in that order.
The first-dose delay of −1 is distinct from the packet's antidepressant
delta. That delta and `IsoPlayer.sleepingPillsTaken` start at zero and
are absent from this save block. The saved initial sleeping tablet
delta is 1. With no active tablet effect, `IsoGameCharacter.updateInternal`
clears the delta to zero, matching the inactive N33 sample.

Ruzoid validates this inactive history before admission and sends
one private 171 snapshot after the local introduction is acknowledged.
The [owner update](game-168-PlayerStats.md#current-owner-updates) checks
the same inactive history for each new survivor record and sends its
projection every second on channel 13.
It preserves the saved bytes, including any independently treated
injury. No observer receives medication data. Unsupported active
medication state cannot be replaced with this inactive projection.
Periodic simulation and the live client's reaction to this initial
Ruzoid update remain **UNVERIFIED**.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
