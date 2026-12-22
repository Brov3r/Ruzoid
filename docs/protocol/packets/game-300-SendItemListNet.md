# SendItemListNet

[Packet index](README.md) · Game ID 300 · `86 01 2c` · **Both directions**

## Build 42.23.0 reference layout

The client submits a contextual list. The server raises a script event for a missing
receiver or forwards the list to the receiver. Nonempty reply interoperability is
UNVERIFIED.

Bool receiver present and optional i16 OnlineID, bool sender present and optional
i16 OnlineID, UTF session ID, bool custom text present and optional UTF custom text.
The client sends an i16 CompressIdenticalItems group count. The server writer also
compresses, but the client reader expects independently sized items. The reference
codec limits server replies to zero entries. Each client group carries a positive
i32 multiplicity, i32 size, [base item fields](game-220-AddItemInInventory.md)
and one i32 instance ID for each additional copy. CompressIdenticalItems.load
limits the sum of item sizes times multiplicities to 64 MiB. The reference
codec checks this budget without expanding any group.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.SendItemListNet` and GameClient
and GameServer receiveSendItemListNet.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
