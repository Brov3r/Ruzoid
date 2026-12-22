# AnimalCommand

[Packet index](README.md) · Game ID 58 · `86 00 3a` · **Both directions**

## Reference layout

A peer sends an animal operation. Genome updates replace genes by name. Other actions
select the animal and its interaction context.

u8 command, u8 flags, i16 animal ID. Command 14 carries an i32 gene count (limited here
to 1024), then i32 ID, UTF name and two alleles per gene. An allele is UTF name, f32
current value and ratio, u8 flags and UTF disorder. Other commands carry i16 player, i16
vehicle, u8 object kind (1 appends i16 index, i32 X/Y and i8 Z), i16 body ID with u8
type 4, three i32 tile coordinates, then i32 -1 for no item. Item-bearing commands
remain UNVERIFIED.

Build 42.23.0 sources include `PacketTypes.PacketType.AnimalCommand` and
`AnimalCommandPacket`, with AnimalGene, AnimalAllele, ObjectIDShort and NetObject.
Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
