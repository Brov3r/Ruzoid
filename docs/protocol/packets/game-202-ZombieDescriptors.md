# ZombieDescriptors

[Packet index](README.md#two-player-observations) · Game ID 202 · `86 00 ca` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 6 | 649–1344 | 2 | R | 3018 | 7266 |

Reference: `PacketTypes.PacketType.ZombieDescriptors`. Observed sizes are samples, not protocol limits.

## Interpretation

Load shared zombie descriptors. The receiver loads shared appearance descriptors using the build's save reader. Descriptor identity is separate from an active zombie's network identity.

**UNVERIFIED** — Nested appearance data, version changes and descriptor reuse.

## Build 42.23.0 reference layout

Server to client. SharedDescriptors.Descriptor.load reads flags (female bit 0, zombie bit 1), i32 descriptor ID, i32 persistent outfit, UTF outfit name, a version-253 HumanVisual and i16 count of ItemVisual records. The client registers this appearance for future use. See the visual details below.

### Visuals

`HumanVisual.save` uses byte flags for hair, beard and skin RGB triples
(bits 2, 1, 3 in that order). Body hair, skin texture and rot stage bytes
precede optional UTF skin, beard and hair names (bits 6, 4, 5). Blood,
dirt and holes each carry a byte length and that many region bytes.
A byte count of body ItemVisual records, UTF loose hair and natural color
flags follow. Bits 2 and 1 select natural hair and beard RGB.

`ItemVisual.save` starts with flags, then UTF full type, alternate model
and clothing name. Bits 0 through 4 select RGB tint, base texture byte,
texture choice byte, f32 hue and UTF decal. Six byte-length arrays follow
for blood, dirt, holes and basic, denim and leather patches.

Source: `PacketTypes.PacketType.ZombieDescriptors` and `GameClient::receiveZombieDescriptors`.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.
