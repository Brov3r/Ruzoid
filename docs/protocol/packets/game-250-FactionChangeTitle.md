# FactionChangeTitle

[Packet index](README.md) · Game ID 250 · `86 00 fa` · **Both directions**

## Build 42.23.0 reference layout

The owner requests a rename. The server updates the faction and forwards the change.
Clients rename their local entry and refresh the faction UI.

UTF current faction name through FactionId and UTF new title.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionChangeTitle` and
FactionChangeTitlePacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid delivery

The original UTF title is the lookup key on both peers. FactionId.set
stores the spelling separately from the mutable group. After the owner
request, FactionChangeTitlePacket.processServer sends the old key and
the accepted new title to clients including the sender. The UI refresh
uses the new spelling. Ruzoid checks title limits and case-insensitive
uniqueness before and after policy edits, reserves both names until
commit, and retires invitations tied to the old spelling. A subscriber
still awaiting initial replay sees only the latest full group.

**UNVERIFIED** with a live client for this transition.
