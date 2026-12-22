# BodyPartSync

[Packet index](README.md#two-player-observations) · Game ID 298 · `86 01 2a` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Server | 1 | 61 | 1 | R | 14518 | 14518 |

Reference: `PacketTypes.PacketType.BodyPartSync` and `BodyPartSyncPacket`. Observed sizes are samples, not protocol limits.

## Build 42.23.0 reference layout

The server changes selected damage fields on a body part. The client resolves the
survivor and applies only the selected fields.

i16 OnlineID, u8 part index 0–16 and i64 field mask. In ascending set-bit order
BodyPart.syncWrite emits one value per bit. Zero-based bits 1–10, 14, 16, 19, 24–26,
28, 30, 32 and 38 are bool flags for bandaged, bitten, bleeding, bleeding stopped,
cauterized, scratched, stitched, deep wound, infection, false infection, alcoholic
bandage, wound infection, glass, three XP gates, splint, bullet, burn wash and cut.
Bits 23 and 34 are UTF bandage type and splint item. Bits 0, 11–13, 15, 17–18,
20–22, 27, 29, 31, 33, 35–37 and 39–40 are f32 health, bandage life, scratch and
bite times, wound infection level, bleeding and deep wound times, stitch time,
alcohol, pain, fracture time, splint factor, burn time, last wash time, plantain,
comfrey and garlic factors, cut time and stiffness. Time units are UNVERIFIED. Bit
41 has no corresponding payload case and is excluded.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.BodyPartSync` and
BodyPartSyncPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
