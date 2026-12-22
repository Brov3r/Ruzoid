# SyncEntityResource

[Packet index](README.md) · Game ID 302 · `86 01 2e` · **Server → client**

## Build 42.23.0 reference layout

The server sends changed resources to nearby clients. The client resolves the entity
and key and loads the corresponding resource.

i64 entity ID and UTF resource key through ResourceID, u8 flags, UTF repeated key,
u8 resource type and u8 I/O (1 input, 2 output, 3 any). Resource.save flags 1, 2 and
4 signal lock, optional f64 progress and optional u8 channel. The codec excludes
flag 8 for a separate flag store. ResourceEnergy (type 3) adds bool energy present,
then when present a bool modded and either UTF name or i8 EnergyType. Two f32 values
encode capacity and stored energy in resource units. ResourceItem (type 1) adds f32
capacity, bool stack-any-item and a compressed group list as in [ID
300](game-300-SendItemListNet.md).

ResourceFluid (type 2) adds FluidContainer.save with a u16 mask. The following
values appear in mask order. Flags 32, 64 and 256 mark locked input, permission
to empty and a hidden amount without consuming additional fields.

| Flag | Value |
| ---: | --- |
| 1 | f32 capacity in fluid units |
| 2 | i8 mixture count then FluidInstance.save records |
| 4 | Replaces the count with exactly one record when flag 2 is set |
| 8 | FluidFilter.save whitelist |
| 16 | FluidFilter.save blacklist |
| 128 | UTF container name |
| 512 | f32 rain collection factor |

Each instance has u8 flags, either an i8 FluidType (flag 1) or a UTF type name
(flag 2), optional packed RGB bytes (flag 4) and f32 amount in fluid units.
Each filter contains a bool whitelist marker, an i8 count of i8 FluidType IDs,
an i8 count of UTF fluid names and an i8 count of u8 FluidCategory IDs (1–12).
Each count immediately precedes its list.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SyncEntityResource` and
SyncEntityResourcePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
