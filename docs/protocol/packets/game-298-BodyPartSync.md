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

## Dressing fields

`ISApplyBandage.complete` calls `syncBodyPart` after applying or removing
a dressing. The Lua binding sends the packet only to the patient.
`BodyPartSyncPacket.write` passes the one-based field numbers to
`BodyPart.syncWrite`. The client runs `BodyPart.sync` for exactly the
same set bits and assigns the received values directly. Delivery is
reliable unordered, independent of [the complete damage update](game-167-PlayerDamage.md#rag-dressing).

For both actions the literal mask is `0xc001966b8e`. Offsets include the
envelope, online ID, part and mask. All flags occupy one byte each.

| Offset | Zero-based bits | Fields in transmission order |
| --- | --- | --- |
| 14–19 | 1, 2, 3, 7, 8, 9 | Bandaged, bitten, bleeding, stitched, deep wound, infection |
| 20–27 | 11, 13 | f32 remaining dressing life, f32 bite time |
| 28 | 14 | Alcoholic dressing, false for a clean rag |
| 29–40 | 17, 18, 20 | f32 bleeding, deep wound and stitch times |
| 41 onward | 23 | UTF dressing full type or zero length after removal |
| Final six bytes | 24, 38, 39 | Bandage XP eligibility, cut flag, f32 cut time |

`BodyPart.setBandaged(false)` clears the type and sets life to zero.
`ByteBufferWriter.putUTF` calls `GameWindow.WriteString`, whose
`StringUTF.save` maps both null and the empty string to two zero bytes.
The reader maps zero length to the empty string. A clean
`Base.RippedSheets` adds 17 bytes. The two source-derived body lengths
are therefore 66 bytes for application and 49 for removal.

Ruzoid projects only the treated window scratch or glass wound after
the [self-treatment transaction](game-122-NetTimedAction.md#applying-a-rag-to-oneself)
commits. This includes the retained positive bleeding timer even when
the dressing suppresses active bleeding. Removal restores bleeding and
any deep wound, keeping the XP gate closed. Mask bits 6 and 12 are
absent, so this packet cannot correct the scratch flag or timer. ID 167
still carries them. Failure, cancellation and replay produce no delta.

**UNVERIFIED** — N14518's length alone cannot identify its mask or
item. Live delivery of either rag form and arrival order against IDs 27
and 167 remain unverified. The [reference codec](../../../crates/protocol/src/reference/community.rs)
checks framing. [Synthetic mask tests](../../../crates/protocol/tests/reference_community.rs)
and [server delivery checks](../../../crates/server/tests/unit/udp/replication/items/bandages.rs)
do not count as capture coverage.
